// SPDX-License-Identifier: GPL-3.0-or-later
// The dialogs of Events and fines.

import { Button, Checkbox, Group, SegmentedControl, Stack, Text } from "@mantine/core";
import { useState } from "react";
import { api, type FineEvent, type FineMark, type FinesRow, type ReceiptRow } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  done,
  FormModal,
  later,
  Money,
  MoneyField,
  Problem,
  showDate,
  TextField,
  today,
  useAction,
} from "../ui";
import { useBox, useOfficer } from "./NotesForms";

export function EventModal({
  edit,
  onClose,
  onSaved,
}: {
  edit: FineEvent | null;
  onClose: () => void;
  onSaved?: (id: number) => void;
}) {
  const [name, setName] = useState(edit?.name ?? "");
  const [date, setDate] = useState(edit?.date ?? today());
  const [rate, setRate] = useState<number | null>(edit?.rate ?? 5000);
  const locked = !!edit?.recorded;
  return (
    <FormModal
      title={edit ? "Edit the event" : "Add an event"}
      submit="Save"
      onClose={onClose}
      onSubmit={async () => {
        if (!rate) throw new Error("Enter the fine for each miss.");
        const id = await api.saveFineEvent({ id: edit?.id ?? null, name, date, rate });
        done("Event saved.");
        onSaved?.(id);
      }}
    >
      <TextField
        label="Event"
        placeholder="1st General Assembly"
        required
        data-autofocus
        value={name}
        onChange={setName}
      />
      <Group grow align="flex-start">
        <DateField label="Date" required value={date} onChange={setDate} />
        <MoneyField
          label="Fine for each miss"
          description={
            locked ? "Fixed, since attendance is recorded" : "For the sign-in and the sign-out"
          }
          inputWrapperOrder={["label", "input", "description"]}
          required
          disabled={locked}
          value={rate}
          onChange={setRate}
        />
      </Group>
    </FormModal>
  );
}

const missedWhat = (m: FineMark) =>
  m.missedIn && m.missedOut ? "sign-in and sign-out" : m.missedIn ? "sign-in" : "sign-out";

/** One student's fines: collect, waive or promise them, or take a waiver back. */
export function MemberFinesModal({
  row,
  events,
  nextReceiptNo,
  onNote,
  onClose,
}: {
  row: FinesRow;
  events: FineEvent[];
  nextReceiptNo: string | null;
  /** Writes a promissory note for these fines instead. */
  onNote: (fines: number[]) => void;
  onClose: () => void;
}) {
  const treasurer = useOfficer("treasurer");
  const box = useBox();
  const lines = events.flatMap((event) => {
    const mark = row.marks.find((m) => m.eventId === event.id);
    return mark && (mark.missedIn || mark.missedOut) ? [{ event, mark }] : [];
  });
  const unpaid = (m: FineMark) => m.amount > m.paid && m.note === null;
  const owed = lines.filter((l) => unpaid(l.mark));
  const promised = row.marks.some((m) => m.note === "open");
  const [left, setLeft] = useState<number[]>([]);
  const [way, setWay] = useState("collect");
  const [receipt, setReceipt] = useState<string | null>(null);
  const number = receipt ?? box.next ?? nextReceiptNo ?? "";
  const [by, setBy] = useState<string | null>(null);
  const [reason, setReason] = useState("");
  const chosen = owed.filter((l) => !left.includes(l.mark.fineId));
  const total = sum(chosen.map((l) => l.mark.amount - l.mark.paid));
  const latest = chosen.reduce((d, l) => later(d, l.event.date), "");
  const [date, setDate] = useState(later(latest, today()));
  const { busy, error, run } = useAction();
  const collecting = way === "collect";
  return (
    <FormModal
      title={`Fines of ${row.name}`}
      submit={
        owed.length === 0
          ? undefined
          : collecting
            ? `Record ${php(total)}`
            : "Waive the chosen fines"
      }
      size="lg"
      disabled={busy || chosen.length === 0}
      extra={
        owed.length > 0 &&
        !promised && (
          <Button
            variant="light"
            disabled={busy || chosen.length === 0}
            onClick={() => onNote(chosen.map((l) => l.mark.fineId))}
          >
            Write a promissory note
          </Button>
        )
      }
      onClose={onClose}
      onSubmit={async () => {
        const fines = chosen.map((l) => l.mark.fineId);
        if (collecting) {
          await api.collectFines({
            fines,
            amount: total,
            receiptNo: number,
            date,
            receivedBy: by ?? treasurer,
            sessionId: box.id,
          });
          done(`Receipt ${number}: ${php(total)} is in the Fines Fund.`);
        } else {
          await api.waiveFines(fines, date, reason);
          done("Fines waived.");
        }
      }}
    >
      <div className="bill">
        {lines.map(({ event, mark }) => {
          const open = unpaid(mark);
          return (
            <div className="row" key={mark.fineId}>
              <div>
                {open ? (
                  <Checkbox
                    size="xs"
                    label={event.name}
                    checked={!left.includes(mark.fineId)}
                    onChange={(e) => {
                      const add = e.currentTarget.checked;
                      setLeft((o) =>
                        add ? o.filter((x) => x !== mark.fineId) : [...o, mark.fineId],
                      );
                    }}
                  />
                ) : (
                  event.name
                )}
                <Text size="xs" c="dimmed">
                  {showDate(event.date)}, missed the {missedWhat(mark)}
                  {mark.waivedReason && `. Waived: ${mark.waivedReason}`}
                </Text>
              </div>
              <Group gap="xs" wrap="nowrap">
                {mark.waivedReason ? (
                  <Button
                    size="compact-xs"
                    variant="subtle"
                    loading={busy}
                    aria-label={`Take back the waiver for ${event.name}`}
                    onClick={() => run(() => api.unwaiveFines([mark.fineId]))}
                  >
                    Take back the waiver
                  </Button>
                ) : (
                  !open &&
                  (mark.note === "open" ? (
                    <Chip tone="warn">On a promissory note</Chip>
                  ) : (
                    <Chip tone="good">Paid</Chip>
                  ))
                )}
                <Money value={mark.amount} />
              </Group>
            </div>
          );
        })}
        {owed.length > 0 && (
          <div className="row total">
            <span>{collecting ? "To collect" : "To waive"}</span>
            <Money value={total} />
          </div>
        )}
      </div>
      <Problem text={error} />
      {owed.length > 0 && (
        <Stack gap="sm">
          <SegmentedControl
            aria-label="What to do"
            data={[
              { value: "collect", label: "Collect" },
              { value: "waive", label: "Waive" },
            ]}
            value={way}
            onChange={setWay}
          />
          {collecting ? (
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
          ) : (
            <Group grow align="flex-start">
              <TextField
                label="Reason"
                placeholder="Excused, with a medical certificate"
                required
                value={reason}
                onChange={setReason}
              />
              <DateField label="Date" required value={date} onChange={setDate} />
            </Group>
          )}
          {collecting && box.field}
          <Text size="xs" c="dimmed">
            {collecting
              ? "The cash goes to Cash on Hand and the Fines Fund. Each fine is paid in full."
              : "Waived fines are no longer owed. The misses stay on the sheet, crossed out."}
          </Text>
        </Stack>
      )}
    </FormModal>
  );
}

/** Takes back a receipt for fines or for a note. */
export function UndoPaymentModal({
  receipt: r,
  undo,
  result,
  onClose,
}: {
  receipt: ReceiptRow;
  undo: (entry: number, date: string, reason: string, by: string) => Promise<unknown>;
  /** What to say once it is undone. */
  result: string;
  onClose: () => void;
}) {
  const treasurer = useOfficer("treasurer");
  const [reason, setReason] = useState("");
  const [by, setBy] = useState<string | null>(null);
  return (
    <FormModal
      title={`Undo receipt ${r.receiptNo}`}
      submit="Undo"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await undo(r.entryId ?? 0, later(r.date, today()), reason, by ?? treasurer);
        done(result);
      }}
    >
      <Text size="sm">
        {r.payer} will owe {php(r.amount)} again. The entry stays on record beside its reversal. If
        only a detail was wrong, undo it and collect again with the right one.
      </Text>
      <TextField label="Reason" required data-autofocus value={reason} onChange={setReason} />
      <TextField label="Recorded by" required value={by ?? treasurer} onChange={setBy} />
    </FormModal>
  );
}
