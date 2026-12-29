// SPDX-License-Identifier: GPL-3.0-or-later
// The payment form of a running session. It stays on the page and gets ready
// for the next student in line after each payment.

import { Alert, Button, Checkbox, Group, Select, Stack, Text } from "@mantine/core";
import { useEffect, useRef, useState } from "react";
import { api, type FeeSchedule, type Member, type MemberInput, type SessionDetail } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  Loaded,
  Money,
  MoneyField,
  Panel,
  Problem,
  showDate,
  TextField,
  useAction,
} from "../ui";
import { standing, useFees, useMembers, YEARS } from "./Enrollment";
import { blankMember, dateFor, MemberFields, meantFor } from "./EnrollmentForms";
import { fromSearch } from "./enroll";
import { OpenNote, yearOf } from "./NotesForms";

export interface Paid {
  member: number;
  entry: number;
  balance: number;
}

const NEW = "new";
const LINE = "desk-member";
const AMOUNT = "desk-amount";

/** After React has drawn the field. */
const focusOn = (id: string) =>
  setTimeout(() => {
    const field = document.getElementById(id);
    field?.focus();
    if (id === AMOUNT && field instanceof HTMLInputElement) field.select();
  }, 0);

export function PaymentDesk({
  session,
  onPaid,
}: {
  session: SessionDetail;
  onPaid: (p: Paid) => void;
}) {
  const members = useMembers();
  const fees = useFees();
  const [member, setMember] = useState<string | null>(null);
  const [adding, setAdding] = useState<MemberInput | null>(null);
  const [search, setSearch] = useState("");
  const [by, setBy] = useState(session.collectors[0] ?? null);
  const [date, setDate] = useState(dateFor(session));
  const [changing, setChanging] = useState(false);
  const m = members.data?.find((x) => String(x.id) === member);
  const meant = meantFor(session.day);
  const courseOf = new Map(members.data?.map((x) => [String(x.id), x.course]));

  const clear = () => {
    setMember(null);
    setAdding(null);
    setSearch("");
    focusOn(LINE);
  };
  const pick = (id: string | null) => {
    if (id !== NEW) {
      setMember(id);
      if (id) focusOn(AMOUNT);
      return;
    }
    setMember(null);
    setAdding({ ...blankMember(meant ?? "irregular"), ...fromSearch(search) });
  };
  return (
    <Panel title="Record a payment" note={`next receipt ${session.nextReceiptNo ?? "not set"}`} pad>
      <Stack gap="sm">
        {adding ? (
          <NewMember
            start={adding}
            onClose={clear}
            onSaved={(id) => {
              setAdding(null);
              setMember(String(id));
              focusOn(AMOUNT);
            }}
          />
        ) : (
          <Loaded query={fees}>
            {(schedule) => (
              <>
                <Select
                  id={LINE}
                  label="Student"
                  placeholder="Type a name, student ID or course"
                  searchable
                  autoFocus
                  openOnFocus={false}
                  selectFirstOptionOnChange
                  clearable
                  maxDropdownHeight={320}
                  searchValue={search}
                  onSearchChange={setSearch}
                  value={member}
                  onChange={pick}
                  data={[
                    ...(members.data ?? []).map((x) => ({
                      value: String(x.id),
                      label: [x.name, x.studentId].filter(Boolean).join(", "),
                    })),
                    { value: NEW, label: "Add a new student" },
                  ]}
                  filter={({ options, search: text }) => {
                    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
                    const found = options.filter(
                      (o) =>
                        "value" in o &&
                        o.value !== NEW &&
                        words.every((w) =>
                          `${o.label} ${courseOf.get(o.value) ?? ""}`.toLowerCase().includes(w),
                        ),
                    );
                    const last = options.filter((o) => "value" in o && o.value === NEW);
                    return [...found.slice(0, 20), ...last];
                  }}
                  renderOption={({ option }) => {
                    const x = members.data?.find((o) => String(o.id) === option.value);
                    if (!x)
                      return (
                        <Text size="sm" fw={600}>
                          {search.trim() ? `Add “${search.trim()}” as a new student` : option.label}
                        </Text>
                      );
                    const [label, tone] = standing(x);
                    return (
                      <Group justify="space-between" wrap="nowrap" w="100%" gap="sm">
                        <div className="option">
                          {x.name}
                          <small>{yearOf(x)}</small>
                        </div>
                        <Chip tone={tone}>{label}</Chip>
                      </Group>
                    );
                  }}
                />
                {m ? (
                  <Bill
                    key={m.id}
                    member={m}
                    meant={meant}
                    schedule={schedule}
                    session={session}
                    by={by}
                    date={date}
                    onClear={clear}
                    onPaid={(p) => {
                      onPaid(p);
                      clear();
                    }}
                  />
                ) : (
                  <Text size="sm" c="dimmed">
                    Choose the student to see what they owe. The arrow keys and Enter work here.
                  </Text>
                )}
              </>
            )}
          </Loaded>
        )}
        {changing ? (
          <Group align="flex-end" wrap="nowrap">
            <Select
              label="Received by"
              style={{ flex: 1 }}
              allowDeselect={false}
              data={session.collectors}
              value={by}
              onChange={setBy}
            />
            <DateField label="Date" required w={160} value={date} onChange={setDate} />
            <Button variant="default" onClick={() => setChanging(false)}>
              Done
            </Button>
          </Group>
        ) : (
          <Text size="xs" c="dimmed">
            Received by {by} on {showDate(date)}.{" "}
            <button type="button" className="link" onClick={() => setChanging(true)}>
              Change
            </button>
          </Text>
        )}
      </Stack>
    </Panel>
  );
}

function NewMember({
  start,
  onClose,
  onSaved,
}: {
  start: MemberInput;
  onClose: () => void;
  onSaved: (id: number) => void;
}) {
  const [v, setV] = useState(start);
  const { busy, error, run } = useAction();
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        let id = 0;
        const ok = await run(async () => {
          id = await api.saveMember(v);
        });
        if (!ok) return;
        onSaved(id);
      }}
    >
      <Stack gap="sm">
        <Text size="sm" fw={600}>
          New student
        </Text>
        <MemberFields value={v} onChange={setV} />
        <Problem text={error} />
        <Group gap="xs">
          <Button type="submit" loading={busy}>
            Add and go to the payment
          </Button>
          <Button variant="default" disabled={busy} onClick={onClose}>
            Back
          </Button>
        </Group>
      </Stack>
    </form>
  );
}

const price = (items: FeeSchedule["items"]) =>
  sum(items.flatMap((i) => i.parts.map((p) => p.amount)));

function Bill({
  member: m,
  meant,
  schedule,
  session,
  by,
  date,
  onClear,
  onPaid,
}: {
  member: Member;
  meant: string | null;
  schedule: FeeSchedule;
  session: SessionDetail;
  by: string | null;
  date: string;
  onClear: () => void;
  onPaid: (p: Paid) => void;
}) {
  const [items, setItems] = useState<number[]>([]);
  // Undefined while the suggested value is used as it is.
  const [amount, setAmount] = useState<number | null | undefined>(undefined);
  const [receipt, setReceipt] = useState<string | null>(null);
  const [handed, setHanded] = useState<number | null>(null);
  const [note, setNote] = useState(false);
  const { busy, error, run } = useAction();

  // The whole form in view, down to its button.
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    form.current?.scrollIntoView({ block: "nearest" });
  }, []);

  const started = !!m.paid;
  const taken = started ? m.items : items;
  const billed = schedule.items.filter((i) => !i.optional || taken.includes(i.id ?? 0));
  const charge = started ? (m.charged ?? 0) : price(billed);
  const owed = charge - (m.paid ?? 0);
  const least = started ? 0 : Math.ceil((charge * schedule.minimumBp) / 10000);
  const pays = amount === undefined ? owed : amount;
  const number = receipt ?? session.nextReceiptNo ?? "";
  const change = handed === null ? null : handed - (pays ?? 0);

  if (owed <= 0)
    return (
      <Alert title={`${m.name} has already paid in full`}>
        <Button size="xs" variant="default" onClick={onClear}>
          Next student
        </Button>
      </Alert>
    );
  if (m.noteId !== null)
    return (
      <Alert color="yellow" title={`${m.name} signed a promissory note for the rest`}>
        <Group gap="xs">
          <Button size="xs" onClick={() => setNote(true)}>
            Take the payment of the note
          </Button>
          <Button size="xs" variant="default" onClick={onClear}>
            Next student
          </Button>
        </Group>
        {note && <OpenNote id={m.noteId} onClose={() => setNote(false)} />}
      </Alert>
    );
  return (
    <form
      ref={form}
      style={{ scrollMarginBottom: 60 }}
      onSubmit={async (e) => {
        e.preventDefault();
        if (busy) return;
        let paid: Paid | null = null;
        await run(async () => {
          if (!pays) throw new Error("Enter the amount received.");
          const { entryId, balance } = await api.collect({
            sessionId: session.id,
            memberId: m.id,
            optionalItems: taken,
            amount: pays,
            receiptNo: number,
            date,
            receivedBy: by,
          });
          paid = { member: m.id, entry: entryId, balance };
        });
        if (paid) onPaid(paid);
      }}
    >
      <Stack gap="sm">
        {meant && m.yearLevel !== meant && (
          <Alert color="yellow">
            {YEARS[m.yearLevel ?? ""] ?? "No year level"}. Today is for {YEARS[meant]} students. You
            can still record this payment.
          </Alert>
        )}
        <div className="bill">
          {schedule.items.map((i) => {
            const on = !i.optional || taken.includes(i.id ?? 0);
            // After the first payment only what was billed is shown.
            if (started && !on) return null;
            return (
              <div className="row" key={i.id}>
                {i.optional ? (
                  <Checkbox
                    size="xs"
                    label={i.name}
                    disabled={started}
                    checked={on}
                    onChange={(e) => {
                      const add = e.currentTarget.checked;
                      setItems((o) => (add ? [...o, i.id ?? 0] : o.filter((x) => x !== i.id)));
                      setAmount(undefined);
                    }}
                  />
                ) : (
                  <span>{i.name}</span>
                )}
                <Text span inherit c={on ? undefined : "dimmed"}>
                  <Money value={price([i])} />
                </Text>
              </div>
            );
          })}
          {started && (
            <div className="row">
              <span>Already paid</span>
              <Money value={-(m.paid ?? 0)} />
            </div>
          )}
          <div className="row total">
            <span>{started ? "Still owed" : "Total"}</span>
            <Money value={owed} />
          </div>
        </div>
        <Group align="flex-end" wrap="nowrap">
          <MoneyField
            id={AMOUNT}
            label="Amount paid"
            required
            style={{ flex: 1 }}
            value={pays}
            onChange={setAmount}
          />
          <TextField
            label="Receipt number"
            required
            style={{ flex: 1 }}
            value={number}
            onChange={setReceipt}
            styles={{ input: { fontFamily: "var(--mono)" } }}
          />
        </Group>
        <Group gap="xs">
          <Button size="compact-sm" variant="default" onClick={() => setAmount(owed)}>
            Full, {php(owed)}
          </Button>
          {least > 0 && least < owed && (
            <Button size="compact-sm" variant="default" onClick={() => setAmount(least)}>
              Minimum {schedule.minimumBp / 100}%, {php(least)}
            </Button>
          )}
        </Group>
        <Group align="flex-end" wrap="nowrap">
          <MoneyField
            label="Cash handed over (optional)"
            style={{ flex: 1 }}
            value={handed}
            onChange={setHanded}
          />
          <Text
            size="sm"
            fw={600}
            style={{ flex: 1 }}
            pb={8}
            c={change !== null && change < 0 ? "var(--warn)" : undefined}
            aria-live="polite"
          >
            {change === null ? "" : change < 0 ? `${php(-change)} short` : `Change: ${php(change)}`}
          </Text>
        </Group>
        <Problem text={error} />
        <Group gap="xs">
          <Button type="submit" loading={busy}>
            Save the payment
          </Button>
          <Button variant="default" disabled={busy} onClick={onClear}>
            Clear
          </Button>
        </Group>
      </Stack>
    </form>
  );
}
