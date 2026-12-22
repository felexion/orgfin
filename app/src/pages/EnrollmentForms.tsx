// SPDX-License-Identifier: GPL-3.0-or-later
// The dialogs of an enrollment day.

import { Alert, Button, Checkbox, Group, SegmentedControl, Select, Text } from "@mantine/core";
import { notifications } from "@mantine/notifications";
import { save } from "@tauri-apps/plugin-dialog";
import { useRef, useState } from "react";
import {
  api,
  type Member,
  type MemberInput,
  type ReceiptRow,
  type Session,
  type SessionDetail,
} from "../api";
import { php, sum } from "../money";
import {
  DateField,
  done,
  FormModal,
  Loaded,
  later,
  MoneyField,
  showDate,
  TextField,
  today,
  useSettings,
} from "../ui";
import { useFees, useMembers, YEARS } from "./Enrollment";

const DAYS = [
  "Day 1: 1st years",
  "Day 2: 2nd years",
  "Day 3: 3rd years",
  "Day 4: 4th years",
  "Day 5: late and irregular",
].map((label, i) => ({ value: String(i + 1), label }));

/** The year level a day is meant for. Day 5 takes everyone. */
const meantFor = (day: number) => (day >= 1 && day <= 4 ? String(day) : null);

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

export function EndModal({ session: s, onClose }: { session: SessionDetail; onClose: () => void }) {
  const [counted, setCounted] = useState<number | null>(null);
  const difference = counted === null ? 0 : counted - s.expectedCash;
  return (
    <FormModal
      title={`End ${s.label}`}
      submit="End the session"
      onClose={onClose}
      onSubmit={async () => {
        if (counted === null) throw new Error("Count the cash and enter the amount.");
        const { backupProblem } = await api.endSession(s.id, counted);
        done("Session ended. The member list can be exported now.");
        if (backupProblem)
          notifications.show({
            title: "No backup was made",
            message: backupProblem,
            color: "orange",
            autoClose: false,
          });
      }}
    >
      <Text size="sm">
        The box should hold {php(s.expectedCash)}: {php(s.openingCash)} starting cash and{" "}
        {php(s.collected)} collected.
      </Text>
      <MoneyField
        label="Cash counted"
        required
        data-autofocus
        value={counted}
        onChange={setCounted}
      />
      {difference !== 0 && (
        <Alert
          color="orange"
          title={`${php(Math.abs(difference))} ${difference < 0 ? "short" : "over"}`}
        >
          <Text size="sm">
            Compare the receipts with the booklet first. The difference is recorded with the
            session, and nothing is posted to the books.
          </Text>
        </Alert>
      )}
      {s.gaps.length > 0 && (
        <Alert color="yellow">Skipped receipt numbers: {s.gaps.join(", ")}</Alert>
      )}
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
const dateFor = (s: Session) => later(s.date, today());

/** Stays open after each payment, ready for the next student in line. */
export function CollectModal({
  session,
  onClose,
}: {
  session: SessionDetail;
  onClose: () => void;
}) {
  const members = useMembers();
  const fees = useFees();
  const [member, setMember] = useState<string | null>(null);
  const [items, setItems] = useState<number[]>([]);
  // Null while the suggested value is used as it is.
  const [amount, setAmount] = useState<number | null | undefined>(undefined);
  const [receipt, setReceipt] = useState<string | null>(null);
  const [by, setBy] = useState<string | null>(session.collectors[0] ?? null);
  const [date, setDate] = useState(dateFor(session));
  const [adding, setAdding] = useState(false);
  const line = useRef<HTMLInputElement>(null);
  return (
    <>
      <Loaded query={fees}>
        {(schedule) => {
          const m = members.data?.find((x) => String(x.id) === member);
          const started = !!m?.paid;
          const taken = started ? m.items : items;
          const price = (list: typeof schedule.items) =>
            sum(list.flatMap((i) => i.parts.map((p) => p.amount)));
          const charge = started
            ? (m.charged ?? 0)
            : price(schedule.items.filter((i) => !i.optional || taken.includes(i.id ?? 0)));
          const owed = charge - (m?.paid ?? 0);
          const least = started ? 0 : Math.ceil((charge * schedule.minimumBp) / 10000);
          const pays = amount === undefined ? (m ? owed : null) : amount;
          const number = receipt ?? session.nextReceiptNo ?? "";
          const meant = meantFor(session.day);
          const pick = (id: string | null) => {
            setMember(id);
            setItems([]);
            setAmount(undefined);
          };
          return (
            <FormModal
              title={`Record a payment, ${session.label}`}
              submit="Save and go to the next"
              size="lg"
              disabled={!m || owed <= 0}
              onClose={onClose}
              onSubmit={async () => {
                if (!m) throw new Error("Choose the member.");
                if (!pays) throw new Error("Enter the amount received.");
                const { balance } = await api.collect({
                  sessionId: session.id,
                  memberId: m.id,
                  optionalItems: taken,
                  amount: pays,
                  receiptNo: number,
                  date,
                  receivedBy: by,
                });
                done(
                  `${m.name}: ${php(pays)}, receipt ${number}. ${balance ? `${php(balance)} still owed.` : "Paid in full."}`,
                );
                pick(null);
                setReceipt(null);
                line.current?.focus();
                return false;
              }}
            >
              <Group align="flex-end" wrap="nowrap">
                <Select
                  ref={line}
                  label="Member"
                  placeholder="Type a name or student ID"
                  required
                  searchable
                  data-autofocus
                  limit={30}
                  style={{ flex: 1 }}
                  nothingFoundMessage="Not on the list yet. Add them as a new member."
                  data={(members.data ?? []).map((x) => ({
                    value: String(x.id),
                    label: [x.name, x.studentId].filter(Boolean).join(", "),
                  }))}
                  value={member}
                  onChange={pick}
                />
                <Button variant="default" onClick={() => setAdding(true)}>
                  New member
                </Button>
              </Group>
              {m && (
                <Text size="sm" c="dimmed">
                  {YEARS[m.yearLevel ?? ""] ?? "No year level"}
                  {m.track && `, ${m.track}`}
                  {started && `. Paid ${php(m.paid ?? 0)} of ${php(charge)} so far`}
                </Text>
              )}
              {m && meant && m.yearLevel !== meant && (
                <Alert color="yellow">
                  Today is for {YEARS[meant]} students. You can still record this payment.
                </Alert>
              )}
              {m && owed <= 0 && <Alert>{m.name} has already paid in full.</Alert>}
              {schedule.items
                .filter((i) => i.optional)
                .map((i) => (
                  <Checkbox
                    key={i.id}
                    label={`${i.name}, ${php(price([i]))}`}
                    description={started ? "Fixed after the first payment" : undefined}
                    disabled={started}
                    checked={taken.includes(i.id ?? 0)}
                    onChange={(e) => {
                      const on = e.currentTarget.checked;
                      setItems((o) => (on ? [...o, i.id ?? 0] : o.filter((x) => x !== i.id)));
                      setAmount(undefined);
                    }}
                  />
                ))}
              <Group grow align="flex-start">
                <MoneyField
                  label="Amount received"
                  description={
                    least && m ? `${php(owed)} in full, or at least ${php(least)}` : undefined
                  }
                  inputWrapperOrder={["label", "input", "description"]}
                  required
                  value={pays}
                  onChange={setAmount}
                />
                <TextField
                  label="Receipt number"
                  description="Check it against the booklet"
                  inputWrapperOrder={["label", "input", "description"]}
                  required
                  value={number}
                  onChange={setReceipt}
                  styles={{ input: { fontFamily: "var(--mono)" } }}
                />
              </Group>
              <Group grow align="flex-start">
                <Select
                  label="Received by"
                  allowDeselect={false}
                  data={session.collectors}
                  value={by}
                  onChange={setBy}
                />
                <DateField label="Date" required value={date} onChange={setDate} />
              </Group>
            </FormModal>
          );
        }}
      </Loaded>
      {adding && (
        <MemberModal
          edit={null}
          year={meantFor(session.day) ?? "irregular"}
          onClose={() => setAdding(false)}
          onSaved={(id) => {
            setMember(String(id));
            setItems([]);
            setAmount(undefined);
          }}
        />
      )}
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
    track: edit?.track ?? "",
  });
  const set = (part: Partial<MemberInput>) => setV((o) => ({ ...o, ...part }));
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
      <Group grow align="flex-start">
        <TextField
          label="Student ID"
          required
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
        <TextField label="Track" value={v.track ?? ""} onChange={(track) => set({ track })} />
      </Group>
      <Text size="xs" c="dimmed">
        Tell the student: the organization keeps these details only to record membership and
        payments, on this computer and its backups, and shares the member list with the Secretary
        General. They may ask to see or correct them (Data Privacy Act of 2012, RA 10173).
      </Text>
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
        await api.exportMembers(chosen?.id ?? null, format, path, today());
        done("Member list saved.");
      }}
    >
      <Text size="sm">
        For the Secretary General to confirm who is a member: student ID, name, year level, track,
        date enrolled, receipt numbers, and whether they paid in full or in part. Everyone listed is
        a confirmed member. No peso amounts.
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
