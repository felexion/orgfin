// SPDX-License-Identifier: GPL-3.0-or-later
// The dialogs of an enrollment day.

import { Alert, Group, SegmentedControl, Select, Text, TextInput } from "@mantine/core";
import { notifications } from "@mantine/notifications";
import { save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import {
  api,
  type Member,
  type MemberInput,
  type ReceiptRow,
  type Session,
  type SessionDetail,
} from "../api";
import { php } from "../money";
import {
  DateField,
  done,
  FormModal,
  later,
  Money,
  MoneyField,
  showDate,
  TextField,
  today,
  useSettings,
} from "../ui";
import { usedTwice, YEARS } from "./Enrollment";
import { CASH, counted } from "./enroll";

const DAYS = [
  "Day 1: 1st years",
  "Day 2: 2nd years",
  "Day 3: 3rd years",
  "Day 4: 4th years",
  "Day 5: late and irregular",
].map((label, i) => ({ value: String(i + 1), label }));

/** The year level a day is meant for. Day 5 takes everyone. */
export const meantFor = (day: number) => (day >= 1 && day <= 4 ? String(day) : null);

export function StartModal({
  sessions,
  onClose,
  onStarted,
}: {
  sessions: Session[];
  onClose: () => void;
  onStarted: (id: number) => void;
}) {
  const settings = useSettings();
  const treasurer = settings.data?.officers.find((o) => o.role === "treasurer")?.fullName ?? "";
  // The day after the last one held.
  const [day, setDay] = useState(String(Math.min(5, (sessions[0]?.day ?? 0) + 1)));
  const [date, setDate] = useState(today());
  const [first, setFirst] = useState("");
  const [cash, setCash] = useState<number | null>(0);
  const [collectors, setCollectors] = useState(sessions[0]?.collectors.join(", ") ?? treasurer);
  return (
    <FormModal
      title="Start an enrollment session"
      submit="Start"
      onClose={onClose}
      onSubmit={async () => {
        if (cash === null) throw new Error("Enter the starting cash, or 0.");
        const id = await api.startSession({
          day: Number(day),
          date,
          firstReceiptNo: first,
          openingCash: cash,
          collectors: collectors.split(","),
        });
        onStarted(id);
      }}
    >
      <Group grow align="flex-start">
        <Select
          label="Day"
          allowDeselect={false}
          data={DAYS}
          value={day}
          onChange={(v) => v && setDay(v)}
        />
        <DateField label="Date" required value={date} onChange={setDate} />
      </Group>
      <Group grow align="flex-start">
        <TextField
          label="First receipt number"
          description="As printed on the next page of the booklet"
          inputWrapperOrder={["label", "input", "description"]}
          required
          data-autofocus
          value={first}
          onChange={setFirst}
        />
        <MoneyField
          label="Starting cash"
          description="Change already in the box, not income"
          inputWrapperOrder={["label", "input", "description"]}
          value={cash}
          onChange={setCash}
        />
      </Group>
      <TextField
        label="Who is collecting"
        description="Separate names with commas"
        inputWrapperOrder={["label", "input", "description"]}
        required
        value={collectors}
        onChange={setCollectors}
      />
    </FormModal>
  );
}

export interface CashCounted {
  /** Null when nothing is counted yet. */
  cash: number | null;
  /** By bill and coin. Empty when only the total was typed. */
  pieces: [denomination: number, pieces: number][];
}
export const NOTHING: CashCounted = { cash: null, pieces: [] };

/** Counts cash by bill and coin, or takes the total. */
export function CashCount({ onChange }: { onChange: (count: CashCounted) => void }) {
  const [way, setWay] = useState("pieces");
  const [pieces, setPieces] = useState<Record<number, string>>({});
  const [typed, setTyped] = useState<number | null>(null);
  const tell = (by: string, bills: Record<number, string>, total: number | null) =>
    onChange(
      by === "pieces"
        ? {
            cash: counted(bills),
            pieces: CASH.map((c): [number, number] => [c, Number(bills[c] ?? 0)]).filter(
              ([, n]) => n > 0,
            ),
          }
        : { cash: total, pieces: [] },
    );
  return (
    <>
      <SegmentedControl
        aria-label="How to enter the cash"
        data={[
          { value: "pieces", label: "By bill and coin" },
          { value: "total", label: "Total only" },
        ]}
        value={way}
        onChange={(v) => {
          setWay(v);
          tell(v, pieces, typed);
        }}
      />
      {way === "pieces" ? (
        <div className="count">
          {CASH.map((c, i) => (
            <div key={c}>
              <span className="num">
                {c < 100 ? "25¢" : `₱${(c / 100).toLocaleString("en-PH")}`}
              </span>
              <TextInput
                aria-label={`Pieces of ${c < 100 ? "25 centavos" : `${c / 100} pesos`}`}
                data-autofocus={i === 0 || undefined}
                inputMode="numeric"
                placeholder="0"
                w={80}
                styles={{ input: { textAlign: "right", fontFamily: "var(--mono)" } }}
                value={pieces[c] ?? ""}
                onChange={(e) => {
                  const text = e.currentTarget.value.replace(/\D/g, "").slice(0, 6);
                  const next = { ...pieces, [c]: text };
                  setPieces(next);
                  tell(way, next, typed);
                }}
              />
              <Text span size="sm" c="dimmed" ta="right" style={{ flex: 1 }}>
                <Money value={c * Number(pieces[c] ?? 0)} />
              </Text>
            </div>
          ))}
        </div>
      ) : (
        <MoneyField
          label="Cash counted"
          required
          value={typed}
          onChange={(v) => {
            setTyped(v);
            tell(way, pieces, v);
          }}
        />
      )}
    </>
  );
}

export function EndModal({ session: s, onClose }: { session: SessionDetail; onClose: () => void }) {
  const [{ cash, pieces }, setCount] = useState<CashCounted>(NOTHING);
  const difference = cash === null ? 0 : cash - s.expectedCash;
  const twice = usedTwice(s);
  return (
    <FormModal
      title={`End ${s.label}`}
      submit="End the session"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        if (cash === null) throw new Error("Count the cash and enter it.");
        const { backupProblem } = await api.endSession(s.id, cash, pieces);
        done("Session ended. Its Summary of Collection can be printed now.");
        if (backupProblem)
          notifications.show({
            title: "No backup was made",
            message: backupProblem,
            color: "orange",
            autoClose: false,
          });
      }}
    >
      {s.gaps.length > 0 && (
        <Alert color="yellow" title="Skipped receipt numbers">
          {s.gaps.join(", ")}. Look for these pages in the booklet before you end the session.
        </Alert>
      )}
      {twice.length > 0 && (
        <Alert color="red" title="Receipt numbers used twice">
          {twice.join(", ")}. Correct the one that was typed wrong.
        </Alert>
      )}
      <CashCount onChange={setCount} />
      <div className="bill">
        <div className="row">
          <span>Starting cash</span>
          <Money value={s.openingCash} />
        </div>
        <div className="row">
          <span>Collected</span>
          <Money value={s.collected} />
        </div>
        <div className="row total">
          <span>The box should hold</span>
          <Money value={s.expectedCash} />
        </div>
        <div className="row total">
          <span>Counted</span>
          <span>{cash === null ? "Not yet" : <Money value={cash} />}</span>
        </div>
      </div>
      {cash !== null &&
        (difference === 0 ? (
          <Alert color="teal">The count matches.</Alert>
        ) : (
          <Alert
            color="orange"
            title={`${php(Math.abs(difference))} ${difference < 0 ? "short" : "over"}`}
          >
            <Text size="sm">
              Compare the receipts with the booklet first. The difference is recorded with the
              session, and nothing is posted to the books.
            </Text>
          </Alert>
        ))}
      <Text size="sm" c="dimmed">
        An ended session can't be reopened. For another round on the same day, start a new session.
        Wrong receipts can still be corrected.
      </Text>
    </FormModal>
  );
}

export function VoidModal({
  session: s,
  onClose,
}: {
  session: SessionDetail;
  onClose: () => void;
}) {
  const [number, setNumber] = useState(s.gaps[0]?.split(" ")[0] ?? s.nextReceiptNo ?? "");
  return (
    <FormModal
      title="Record a spoiled receipt"
      submit="Record"
      onClose={onClose}
      onSubmit={async () => {
        await api.voidReceipt(s.id, number, dateFor(s));
        done(`Receipt ${number} is recorded as spoiled.`);
      }}
    >
      <Text size="sm">
        For a booklet page that was torn or written wrong. Its number is then not reported as
        skipped. Keep the page in the booklet.
      </Text>
      <TextField
        label="Receipt number"
        required
        data-autofocus
        value={number}
        onChange={setNumber}
      />
    </FormModal>
  );
}

/** Today, or the session's own date when that is later. */
export const dateFor = (s: Session) => later(s.date, today());

export const blankMember = (yearLevel: string): MemberInput => ({
  id: null,
  studentId: "",
  lastName: "",
  firstName: "",
  middleName: "",
  suffix: "",
  yearLevel,
  courseId: null,
  trackId: null,
  oldTrack: null,
});

export function MemberFields({
  value: v,
  onChange,
}: {
  value: MemberInput;
  onChange: (v: MemberInput) => void;
}) {
  const set = (part: Partial<MemberInput>) => onChange({ ...v, ...part });
  const courses = useSettings().data?.courses ?? [];
  const active = courses.filter((c) => !c.retired);
  // Filled in when there is only one.
  const course = courses.find(
    (c) => c.id === (v.courseId ?? (active.length === 1 && active[0]?.id)),
  );
  const tracks = course?.tracks.filter((t) => !t.retired || t.id === v.trackId) ?? [];
  const option = (x: { id: number; name: string }) => ({ value: String(x.id), label: x.name });
  return (
    <>
      <Group grow align="flex-start">
        <TextField
          label="Student ID"
          required
          autoFocus
          data-autofocus
          value={v.studentId}
          onChange={(studentId) => set({ studentId })}
        />
        <Select
          label="Year level"
          allowDeselect={false}
          data={Object.entries(YEARS).map(([value, label]) => ({ value, label }))}
          value={v.yearLevel}
          onChange={(yearLevel) => yearLevel && set({ yearLevel })}
        />
      </Group>
      <Group grow align="flex-start">
        <TextField
          label="Last name"
          required
          value={v.lastName}
          onChange={(lastName) => set({ lastName })}
        />
        <TextField
          label="First name"
          required
          value={v.firstName}
          onChange={(firstName) => set({ firstName })}
        />
      </Group>
      <Group grow align="flex-start">
        <TextField
          label="Middle name"
          value={v.middleName ?? ""}
          onChange={(middleName) => set({ middleName })}
        />
        <TextField
          label="Suffix"
          placeholder="Jr."
          value={v.suffix ?? ""}
          onChange={(suffix) => set({ suffix })}
        />
      </Group>
      {courses.length > 0 && (
        <Group grow align="flex-start">
          <Select
            label="Course"
            required
            placeholder="Choose the course"
            allowDeselect={false}
            data={courses.filter((c) => !c.retired || c.id === v.courseId).map(option)}
            value={course ? String(course.id) : null}
            onChange={(id) => id && set({ courseId: Number(id), trackId: null })}
          />
          {tracks.length > 0 && (
            <Select
              label="Track"
              placeholder="None"
              clearable
              data={tracks.map(option)}
              value={v.trackId === null ? null : String(v.trackId)}
              onChange={(id) =>
                set({ courseId: course?.id ?? null, trackId: id === null ? null : Number(id) })
              }
            />
          )}
        </Group>
      )}
      {v.oldTrack && v.trackId === null && (
        <Text size="xs" c="dimmed">
          Typed as the track before there was a list: {v.oldTrack}.
        </Text>
      )}
      <Text size="xs" c="dimmed">
        Tell the student: the organization keeps these details only to record membership and
        payments, on this computer and its backups, and shares the member list with the Secretary
        General. They may ask to see or correct them (Data Privacy Act of 2012, RA 10173).
      </Text>
    </>
  );
}

export function MemberModal({
  edit,
  year,
  onClose,
  onSaved,
}: {
  edit: Member | null;
  year: string;
  onClose: () => void;
  onSaved?: (id: number) => void;
}) {
  const [v, setV] = useState<MemberInput>({
    id: edit?.id ?? null,
    studentId: edit?.studentId ?? "",
    lastName: edit?.lastName ?? "",
    firstName: edit?.firstName ?? "",
    middleName: edit?.middleName ?? "",
    suffix: edit?.suffix ?? "",
    yearLevel: edit?.yearLevel ?? year,
    courseId: edit?.courseId ?? null,
    trackId: edit?.trackId ?? null,
    oldTrack: edit?.oldTrack ?? null,
  });
  return (
    <FormModal
      title={edit ? "Edit a member" : "Add a member"}
      submit="Save"
      onClose={onClose}
      onSubmit={async () => {
        const id = await api.saveMember(v);
        done("Member saved.");
        onSaved?.(id);
      }}
    >
      <MemberFields value={v} onChange={setV} />
    </FormModal>
  );
}

interface Fix {
  entry: number;
  receipt: ReceiptRow;
  collectors: string[];
  onClose: () => void;
}

const fixDate = (r: ReceiptRow) => later(r.date, today());

export function CorrectModal({ entry, receipt: r, collectors, onClose }: Fix) {
  const [amount, setAmount] = useState<number | null>(r.amount);
  const [number, setNumber] = useState(r.receiptNo);
  const [reason, setReason] = useState("");
  const [by, setBy] = useState(collectors[0] ?? "");
  return (
    <FormModal
      title={`Correct receipt ${r.receiptNo}`}
      submit="Correct it"
      onClose={onClose}
      onSubmit={async () => {
        if (!amount) throw new Error("Enter the right amount.");
        if (amount === r.amount && number.trim() === r.receiptNo)
          throw new Error("Nothing was changed.");
        await api.correctReceipt({
          entryId: entry,
          amount,
          receiptNo: number,
          date: fixDate(r),
          reason,
          recordedBy: by,
        });
        done("Receipt corrected.");
      }}
    >
      <Text size="sm">
        {r.payer}, {showDate(r.date)}. Match the entry to the paper receipt. The wrong entry stays
        on record beside its reversal. If it was recorded for the wrong member, undo it instead.
      </Text>
      <Group grow>
        <MoneyField label="Amount" required value={amount} onChange={setAmount} />
        <TextField label="Receipt number" required value={number} onChange={setNumber} />
      </Group>
      <TextField label="Reason" required value={reason} onChange={setReason} />
      <TextField label="Recorded by" required value={by} onChange={setBy} />
    </FormModal>
  );
}

export function UndoReceiptModal({ entry, receipt: r, collectors, onClose }: Fix) {
  const [reason, setReason] = useState("");
  const [by, setBy] = useState(collectors[0] ?? "");
  return (
    <FormModal
      title={`Undo receipt ${r.receiptNo}`}
      submit="Undo"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.undoReceipt(entry, fixDate(r), reason, by);
        done("Receipt undone.");
      }}
    >
      <Text size="sm">
        For a payment that should not be recorded, such as one for the wrong member. {r.payer} is no
        longer credited with {php(r.amount)}. The entry stays on record beside its reversal.
      </Text>
      <TextField label="Reason" required data-autofocus value={reason} onChange={setReason} />
      <TextField label="Recorded by" required value={by} onChange={setBy} />
    </FormModal>
  );
}

export function ExportModal({
  sessions,
  session,
  onClose,
}: {
  sessions: Session[];
  session: number | null;
  onClose: () => void;
}) {
  const [scope, setScope] = useState(session === null ? "all" : String(session));
  const [format, setFormat] = useState<"xlsx" | "pdf">("xlsx");
  const chosen = sessions.find((s) => String(s.id) === scope);
  return (
    <FormModal
      prints
      title="Export the member list"
      submit="Choose where to save"
      onClose={onClose}
      onSubmit={async () => {
        const what = chosen ? `Day ${chosen.day} ${chosen.date}` : `all sessions ${today()}`;
        const path = await save({
          title: "Save the member list",
          defaultPath: `Member list ${what}.${format}`,
          filters: [
            format === "xlsx"
              ? { name: "Excel workbook", extensions: ["xlsx"] }
              : { name: "PDF", extensions: ["pdf"] },
          ],
        });
        if (!path) return false;
        const number = await api.exportMembers(chosen?.id ?? null, format, path, today());
        done(`Member list ${number} saved.`);
      }}
    >
      <Text size="sm">
        For the Secretary General to confirm who is a member: student ID, name, course, year level,
        track, date enrolled, receipt numbers, and whether they paid in full or in part. Everyone
        listed is a confirmed member. No peso amounts.
      </Text>
      <Select
        label="Members of"
        allowDeselect={false}
        data={[
          { value: "all", label: "All enrollment sessions this semester" },
          ...sessions
            .filter((s) => s.members > 0)
            .map((s) => ({ value: String(s.id), label: `${s.label}, ${showDate(s.date)}` })),
        ]}
        value={scope}
        onChange={(v) => v && setScope(v)}
      />
      <SegmentedControl
        aria-label="File type"
        data={[
          { value: "xlsx", label: "Excel" },
          { value: "pdf", label: "PDF to sign" },
        ]}
        value={format}
        onChange={(v) => setFormat(v as "xlsx" | "pdf")}
      />
      <Text size="xs" c="dimmed">
        The file holds personal information. Give it only to the Secretary General, and delete
        copies you no longer need.
      </Text>
    </FormModal>
  );
}
