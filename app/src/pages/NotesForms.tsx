// SPDX-License-Identifier: GPL-3.0-or-later
// The dialogs of the promissory notes: write one, take its payment, void it.

import {
  Alert,
  Checkbox,
  Group,
  Loader,
  SegmentedControl,
  Select,
  Stack,
  Text,
  Textarea,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { api, type Issued, type Note, type NotesBook } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  done,
  FormModal,
  later,
  Money,
  message,
  ParsedField,
  Problem,
  showDate,
  TextField,
  today,
  useSettings,
} from "../ui";
import { DocumentButtons } from "./Documents";
import { useMembers, useSessions, YEARS } from "./Enrollment";
import { useFines } from "./Fines";
import { MadeModal } from "./Papers";
import { monthsAfter, noteName, notesLeft, overdue } from "./promises";

export const useNotes = () => useQuery({ queryKey: ["notes"], queryFn: api.notes });

const REASONS = [
  { value: "hardship", label: "Financial hardship" },
  { value: "pending_disbursement", label: "Confirmed pending disbursement" },
  { value: "emergency", label: "Special emergency" },
];

export const useOfficer = (role: string) =>
  useSettings().data?.officers.find((o) => o.role === role)?.fullName ?? "";

/**
 * Whether a payment goes into the cash box of the running session, which is
 * most likely when there is one.
 */
export function useBox(): { id: number | null; next: string | null; field: ReactNode } {
  const running = useSessions().data?.find((s) => s.state === "running");
  const detail = useQuery({
    queryKey: ["session", running?.id],
    queryFn: () => api.session(running?.id ?? 0),
    enabled: !!running,
  }).data;
  const [on, setOn] = useState(true);
  if (!running) return { id: null, next: null, field: null };
  return {
    id: on ? running.id : null,
    next: on ? (detail?.nextReceiptNo ?? null) : null,
    field: (
      <Checkbox
        label={`The cash goes in the box of the running session, ${running.label}`}
        checked={on}
        onChange={(e) => setOn(e.currentTarget.checked)}
      />
    ),
  };
}

function MembersField({
  value,
  onChange,
}: {
  value: number | null;
  onChange: (v: number | null) => void;
}) {
  return (
    <ParsedField
      label="Members you expect this semester"
      description="Sets how many fee notes may be written"
      inputWrapperOrder={["label", "input", "description"]}
      required
      value={value}
      onChange={onChange}
      parse={(t) => (/^\d{1,6}$/.test(t.trim()) ? Number(t) : null)}
      format={String}
      problem="Type a whole number, such as 250"
    />
  );
}

export function LimitModal({
  policy: p,
  onClose,
}: {
  policy: NotesBook["policy"];
  onClose: () => void;
}) {
  const [expected, setExpected] = useState(p.expectedMembers);
  return (
    <FormModal
      title="Limit on fee notes"
      submit="Save"
      onClose={onClose}
      onSubmit={async () => {
        await api.setExpectedMembers(expected ?? 0);
        done("Limit saved.");
      }}
    >
      <Text size="sm">
        Up to {p.capBp / 100}% of the members you expect may have a promissory note for their fees.
        Notes for fines don't count.
      </Text>
      <MembersField value={expected} onChange={setExpected} />
      {expected !== null && (
        <Text size="sm">
          Limit: {Math.floor((expected * p.capBp) / 10000)} notes. Written so far: {p.used}.
        </Text>
      )}
    </FormModal>
  );
}

/** Writes a note for the rest of the fees, or for fines, and prints it. */
export function WriteModal({
  member: start,
  fines: chosen,
  onClose,
}: {
  member?: number;
  /** Fines already chosen. Makes it a note for fines. */
  fines?: number[];
  onClose: () => void;
}) {
  const members = useMembers().data;
  const sheet = useFines().data;
  const book = useNotes().data;
  const president = useOfficer("president");
  const [paper, setPaper] = useState<Issued | null>(null);
  const [member, setMember] = useState(start ?? null);
  const [kind, setKind] = useState(chosen ? "fines" : "fee");
  const [taken, setTaken] = useState<number[] | null>(chosen ?? null);
  const [issued, setIssued] = useState(today());
  const [due, setDue] = useState<string | null>(null);
  const [reason, setReason] = useState<string | null>(null);
  const [explanation, setExplanation] = useState("");
  const [checked, setChecked] = useState(false);
  const [approved, setApproved] = useState<string | null>(null);
  const [expected, setExpected] = useState<number | null>(null);
  if (paper)
    return (
      <MadeModal title="Promissory note written" paper={paper} what="note" onClose={onClose}>
        <Text size="sm">
          It has two copies on one page: one to keep and one for the student. Have both signed.
        </Text>
      </MadeModal>
    );
  if (!members || !sheet || !book)
    return (
      <FormModal title="Write a promissory note" onClose={onClose} onSubmit={async () => undefined}>
        <Loader />
      </FormModal>
    );

  const holds = (id: number, of: Note["kind"]) =>
    book.notes.some((n) => n.memberId === id && n.kind === of && n.status === "open");
  const feeOf = (id: number) => {
    const m = members.find((x) => x.id === id);
    return m?.paid && !holds(id, "fee") ? (m.charged ?? 0) - m.paid : 0;
  };
  const finesOf = (id: number) => {
    if (holds(id, "fines")) return [];
    const marks = [sheet, sheet.earlier].flatMap(
      (s) => s.rows.find((r) => r.memberId === id)?.marks ?? [],
    );
    return marks
      .filter((m) => m.amount > m.paid && m.note === null)
      .map((m) => ({
        id: m.fineId,
        amount: m.amount - m.paid,
        event: [...sheet.earlier.events, ...sheet.events].find((e) => e.id === m.eventId),
      }));
  };
  const fee = member === null ? 0 : feeOf(member);
  const fines = member === null ? [] : finesOf(member);
  const what = fee > 0 && fines.length > 0 ? kind : fee > 0 ? "fee" : "fines";
  const listed = fines.filter((f) => taken === null || taken.includes(f.id));
  const total = what === "fee" ? fee : sum(listed.map((f) => f.amount));
  const usual = monthsAfter(issued, book.policy.termMonths);
  const left = notesLeft(book.policy);
  return (
    <FormModal
      title="Write a promissory note"
      submit={total > 0 ? `Write the note for ${php(total)}` : "Write the note"}
      size="lg"
      disabled={total <= 0}
      onClose={onClose}
      onSubmit={async () => {
        if (!reason) throw new Error("Choose the reason for the note.");
        if (what === "fee" && left === null) await api.setExpectedMembers(expected ?? 0);
        setPaper(
          await api.issueNote({
            memberId: member ?? 0,
            fines: what === "fee" ? [] : listed.map((f) => f.id),
            issuedOn: issued,
            dueOn: due,
            reason,
            explanation,
            documentsVerified: checked,
            approvedBy: approved ?? president,
          }),
        );
        return false;
      }}
    >
      <Select
        label="Student"
        placeholder="Type a name or student ID"
        description="Only students who owe fees after a first payment, or fines"
        inputWrapperOrder={["label", "input", "description"]}
        searchable
        required
        limit={30}
        nothingFoundMessage="No student who can have a note matches."
        data={members
          .filter((m) => m.id === start || feeOf(m.id) > 0 || finesOf(m.id).length > 0)
          .map((m) => ({
            value: String(m.id),
            label: [m.name, m.studentId].filter(Boolean).join(", "),
          }))}
        value={member === null ? null : String(member)}
        onChange={(v) => {
          setMember(v === null ? null : Number(v));
          setTaken(null);
        }}
      />
      {member !== null && total <= 0 && fines.length === 0 && (
        <Alert color="yellow">
          Nothing can go on a new note. Each student may have one unpaid note for fees and one for
          fines.
        </Alert>
      )}
      {fee > 0 && fines.length > 0 && (
        <SegmentedControl
          aria-label="What the note is for"
          data={[
            { value: "fee", label: `Fees, ${php(fee)}` },
            { value: "fines", label: `Fines, ${php(sum(fines.map((f) => f.amount)))}` },
          ]}
          value={kind}
          onChange={setKind}
        />
      )}
      {what === "fines" && fines.length > 0 && (
        <div className="bill">
          {fines.map((f) => (
            <div className="row" key={f.id}>
              <Checkbox
                size="xs"
                label={`${f.event?.name}, ${showDate(f.event?.date ?? null)}`}
                checked={listed.some((l) => l.id === f.id)}
                onChange={(e) => {
                  const add = e.currentTarget.checked;
                  const now = listed.map((l) => l.id);
                  setTaken(add ? [...now, f.id] : now.filter((x) => x !== f.id));
                }}
              />
              <Money value={f.amount} />
            </div>
          ))}
        </div>
      )}
      {what === "fee" && fee > 0 && (
        <>
          <div className="bill">
            <div className="row total">
              <span>Rest of the fees</span>
              <Money value={fee} />
            </div>
          </div>
          {left === null ? (
            <MembersField value={expected} onChange={setExpected} />
          ) : (
            <Text size="sm" c={left === 0 ? "var(--bad)" : "dimmed"}>
              {book.policy.used} of {book.policy.cap} fee notes are written this semester.
            </Text>
          )}
        </>
      )}
      <Group grow align="flex-start">
        <DateField label="Signed on" required value={issued} onChange={setIssued} />
        <DateField
          label="Promised date"
          description={
            due === null
              ? `${book.policy.termMonths === 1 ? "One month" : `${book.policy.termMonths} months`} after, unless you change it`
              : undefined
          }
          inputWrapperOrder={["label", "input", "description"]}
          required
          value={due ?? usual}
          onChange={setDue}
        />
      </Group>
      <Select label="Reason" required data={REASONS} value={reason} onChange={setReason} />
      <Textarea
        label="The student's explanation"
        required
        autosize
        minRows={2}
        maxLength={400}
        value={explanation}
        onChange={(e) => setExplanation(e.currentTarget.value)}
      />
      <Checkbox
        label="I checked the supporting documents"
        checked={checked}
        onChange={(e) => setChecked(e.currentTarget.checked)}
      />
      <TextField
        label="Approved by"
        required
        value={approved ?? president}
        onChange={setApproved}
      />
    </FormModal>
  );
}

const Row = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="row">
    <span>{label}</span>
    <span>{children}</span>
  </div>
);

export function NoteState({ note: n }: { note: Note }) {
  if (n.status === "paid") return <Chip tone="good">Paid</Chip>;
  if (n.status === "void") return <Chip>Void</Chip>;
  return overdue(n, today()) ? <Chip tone="bad">Overdue</Chip> : <Chip tone="warn">Unpaid</Chip>;
}

/** One note: what it says, its payment, and a way to void it. */
export function NoteModal({
  note: n,
  nextReceiptNo,
  onClose,
}: {
  note: Note;
  nextReceiptNo: string | null;
  onClose: () => void;
}) {
  const treasurer = useOfficer("treasurer");
  const box = useBox();
  const [way, setWay] = useState("pay");
  const [receipt, setReceipt] = useState<string | null>(null);
  const [date, setDate] = useState(later(n.issuedOn, today()));
  const [by, setBy] = useState<string | null>(null);
  const [reason, setReason] = useState("");
  const open = n.status === "open";
  const paying = way === "pay";
  const route = useQuery({
    queryKey: ["route", n.id, date],
    queryFn: () => api.noteRoute(n.id, date),
    enabled: open && paying && !!date,
    retry: false,
  });
  const late = date > n.dueOn;
  const number = receipt ?? box.next ?? nextReceiptNo ?? "";
  return (
    <FormModal
      title={`Promissory note of ${n.name}`}
      submit={open ? (paying ? `Record ${php(n.amount)}` : "Void the note") : undefined}
      danger={open && !paying}
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        if (paying) {
          await api.payNote({
            noteId: n.id,
            amount: n.amount,
            receiptNo: number,
            date,
            receivedBy: by ?? treasurer,
            sessionId: box.id,
          });
          done(`Receipt ${number}: the note of ${php(n.amount)} is paid.`);
        } else {
          await api.voidNote(n.id, date, reason);
          done("Note voided. What it covered is owed again.");
        }
      }}
    >
      <div className="bill">
        <Row label="Note">
          <Group gap="xs">
            <span className="num">{noteName(n)}</span>
            <NoteState note={n} />
          </Group>
        </Row>
        <Row label="For">
          {n.imported
            ? "A balance from before OrgFin"
            : n.kind === "fee"
              ? "Membership fees"
              : n.events.join(", ")}
        </Row>
        <Row label="Signed">{showDate(n.issuedOn)}</Row>
        <Row label="Promised date">{showDate(n.dueOn)}</Row>
        {n.explanation && <Row label="Explanation">{n.explanation}</Row>}
        {n.approvedBy && <Row label="Approved by">{n.approvedBy}</Row>}
        {n.paidOn && (
          <Row label="Paid">
            {showDate(n.paidOn)}, receipt <span className="num">{n.receiptNo}</span>
          </Row>
        )}
        {n.voidReason && (
          <Row label="Voided">
            {showDate(n.voidedOn)}: {n.voidReason}
          </Row>
        )}
        <div className="row total">
          <span>Amount</span>
          <Money value={n.amount} />
        </div>
      </div>
      {n.documentId !== null && n.number && (
        <DocumentButtons id={n.documentId} number={n.number} what="note" />
      )}
      {open && (
        <Stack gap="sm">
          <SegmentedControl
            aria-label="What to do"
            data={[
              { value: "pay", label: "Take the payment" },
              { value: "void", label: "Void the note" },
            ]}
            value={way}
            onChange={setWay}
          />
          {paying ? (
            <>
              <Group grow align="flex-start">
                <TextField
                  label="Receipt number"
                  required
                  data-autofocus
                  value={number}
                  onChange={setReceipt}
                  styles={{ input: { fontFamily: "var(--mono)" } }}
                />
                <DateField label="Date" required value={date} onChange={setDate} />
                <TextField label="Received by" value={by ?? treasurer} onChange={setBy} />
              </Group>
              {box.field}
              <Alert
                color={late ? "yellow" : "teal"}
                title={late ? "Paid after the promised date" : "Paid on time"}
              >
                {route.data?.map((r) => (
                  <Group key={r.fund} justify="space-between">
                    <Text size="sm">{r.fund}</Text>
                    <Money value={r.amount} />
                  </Group>
                ))}
                {late && (
                  <Text size="sm">Nothing extra is charged. Only the fund is different.</Text>
                )}
              </Alert>
              <Problem text={route.error ? message(route.error) : null} />
            </>
          ) : (
            <>
              <Group grow align="flex-start">
                <TextField label="Reason" required value={reason} onChange={setReason} />
                <DateField label="Date" required value={date} onChange={setDate} />
              </Group>
              <Text size="xs" c="dimmed">
                For a note written by mistake. The student still owes{" "}
                {n.imported ? "nothing for it in OrgFin after this" : "what it covered"}.
              </Text>
            </>
          )}
        </Stack>
      )}
    </FormModal>
  );
}

/** The open note of a member on their fees, to take its payment. */
export function OpenNote({ id, onClose }: { id: number; onClose: () => void }) {
  const book = useNotes().data;
  const note = book?.notes.find((n) => n.id === id);
  return note && book ? (
    <NoteModal note={note} nextReceiptNo={book.nextReceiptNo} onClose={onClose} />
  ) : null;
}

/** The student ID, course and year under a name. */
export const yearOf = (x: {
  studentId: string | null;
  course: string | null;
  yearLevel: string | null;
}) => [x.studentId, x.course, YEARS[x.yearLevel ?? ""]].filter(Boolean).join(", ");
