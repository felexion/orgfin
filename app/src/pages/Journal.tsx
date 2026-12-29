// SPDX-License-Identifier: GPL-3.0-or-later
// Income, deposits and withdrawals, and every entry ever posted.

import { Alert, Button, Group, Select, Stack, Table, Text, TextInput } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type JournalEntry, type Settings } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  done,
  Empty,
  FormModal,
  Loaded,
  Money,
  MoneyField,
  PageTitle,
  ShareEditor,
  type ShareRow,
  shareRow,
  showDate,
  TextField,
  today,
  toShares,
  useClosed,
  useSettings,
  useSorted,
  usualPlace,
} from "../ui";
import { useBooklets } from "./Booklets";

export const KINDS: Record<string, string> = {
  opening_balance: "Opening balance",
  income: "Income",
  location_transfer: "Deposit or withdrawal",
  fund_transfer: "Moved between funds",
  disbursement: "Cash released",
  cash_return: "Cash returned",
  petty_cash_spend: "Petty cash spent",
  bank_adjustment: "Interest or bank charge",
  interest: "Bank interest",
  tax: "Withholding tax",
  charge: "Bank charge",
  reversal: "Undone entry",
  semester_close: "Moved to the next semester",
};

/** What an entry is called. */
const kindOf = (e: JournalEntry) => KINDS[e.bankType ?? e.kind] ?? e.kind;

type Dialog = "income" | "transfer" | "opening" | JournalEntry | null;

/** What an entry moves: into or out of the funds, or between places. */
const moved = (e: JournalEntry) =>
  Math.max(
    sum(e.lines.map((l) => Math.max(l.amount, 0))),
    -sum(e.lines.map((l) => Math.min(l.amount, 0))),
  );

export function Journal({ go, find }: { go: Go; find: string | undefined }) {
  const day = today();
  const journal = useQuery({ queryKey: ["journal"], queryFn: api.journal });
  const overview = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) });
  const settings = useSettings();
  const [dialog, setDialog] = useState<Dialog>(null);
  const [filter, setFilter] = useState(find ?? "");
  const order = useSorted("journal", {
    date: (e: JournalEntry) => e.date,
    type: kindOf,
    amount: moved,
  });
  const close = () => setDialog(null);
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (e: JournalEntry) => {
    const text = [
      kindOf(e),
      e.date,
      showDate(e.date),
      e.reference,
      e.category,
      e.project,
      e.dvNumber,
      e.pcvNumber,
      e.resolution && `Resolution No. ${e.resolution}`,
      e.reason,
      ...e.lines.flatMap((l) => [l.fund, l.location, php(Math.abs(l.amount))]),
    ]
      .join(" ")
      .toLowerCase();
    return words.every((w) => text.includes(w));
  };
  return (
    <>
      <PageTitle title="Income and deposits">
        {overview.data?.canOpenBalances && (
          <Button variant="default" onClick={() => setDialog("opening")}>
            Opening balances
          </Button>
        )}
        <Button variant="default" onClick={() => setDialog("transfer")}>
          Deposit or withdraw
        </Button>
        <Button onClick={() => setDialog("income")}>Record income</Button>
      </PageTitle>
      <TextInput
        placeholder="Find by fund, reference, project, date or amount"
        aria-label="Find entries"
        value={filter}
        onChange={(e) => setFilter(e.currentTarget.value)}
        mb="sm"
      />
      <Loaded query={journal}>
        {(entries) => {
          const shown = order.rows(entries.filter(matches));
          return (
            <Table verticalSpacing="sm">
              <Table.Thead>
                <Table.Tr>
                  {order.head({ date: "Date" })}
                  {order.head({ type: "Entry" })}
                  {order.head({ amount: "Amount by fund and place" })}
                  <Table.Th />
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {shown.length === 0 && (
                  <Empty columns={4}>
                    {entries.length ? "No entry matches." : "Nothing is recorded yet."}
                  </Empty>
                )}
                {shown.map((e) => (
                  <Entry key={e.id} entry={e} go={go} onUndo={() => setDialog(e)} />
                ))}
              </Table.Tbody>
            </Table>
          );
        }}
      </Loaded>
      {settings.data && dialog === "income" && (
        <IncomeModal settings={settings.data} onClose={close} />
      )}
      {settings.data && dialog === "transfer" && (
        <TransferModal settings={settings.data} onClose={close} />
      )}
      {dialog === "opening" && <OpeningModal onClose={close} />}
      {settings.data && dialog && typeof dialog === "object" && (
        <UndoModal entry={dialog} settings={settings.data} onClose={close} />
      )}
    </>
  );
}

function Entry({ entry: e, go, onUndo }: { entry: JournalEntry; go: Go; onUndo: () => void }) {
  const closed = useClosed();
  return (
    <Table.Tr style={{ verticalAlign: "top" }}>
      <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(e.date)}</Table.Td>
      <Table.Td>
        <Group gap="xs">
          <Text size="sm" fw={600}>
            {kindOf(e)}
          </Text>
          <Text size="xs" c="dimmed">
            No. {e.id}
          </Text>
          {e.reversedBy && <Chip>Undone by No. {e.reversedBy}</Chip>}
        </Group>
        {e.reverses && <Text size="sm">Undoes No. {e.reverses}</Text>}
        {e.category && <Text size="sm">{e.category}</Text>}
        {e.project && (
          <Text size="sm">
            {e.dvNumber} {e.project}
          </Text>
        )}
        {e.pcvNumber && <Text size="sm">{e.pcvNumber}</Text>}
        {e.resolution && <Text size="sm">Resolution No. {e.resolution}</Text>}
        {e.reference && (
          <Text size="sm" c="dimmed">
            Ref. {e.reference}
          </Text>
        )}
        {e.reason && (
          <Text size="sm" c="dimmed">
            {e.reason} ({e.recordedBy})
          </Text>
        )}
      </Table.Td>
      <Table.Td>
        {e.lines.map((l) => (
          <Group key={`${l.fund}|${l.location}`} justify="space-between" gap="md" wrap="nowrap">
            <Text size="sm" c={l.fund ? undefined : "dimmed"}>
              {l.fund ?? l.location}
              {l.fund && l.location && (
                <Text span size="xs" c="dimmed">
                  {" "}
                  in {l.location}
                </Text>
              )}
            </Text>
            <Text size="sm" c={l.fund ? undefined : "dimmed"}>
              <Money value={l.amount} />
            </Text>
          </Group>
        ))}
      </Table.Td>
      <Table.Td ta="right">
        {e.reversible && !closed && (
          <Button size="compact-xs" variant="subtle" color="red" onClick={onUndo}>
            Undo
          </Button>
        )}
        {e.expenseId && (
          <Button
            size="compact-xs"
            variant="subtle"
            onClick={() => go("expenses", e.expenseId ?? undefined)}
          >
            Expense
          </Button>
        )}
        {e.pcvNumber && (
          <Button size="compact-xs" variant="subtle" onClick={() => go("petty")}>
            Voucher
          </Button>
        )}
      </Table.Td>
    </Table.Tr>
  );
}

function UndoModal({
  entry,
  settings,
  onClose,
}: {
  entry: JournalEntry;
  settings: Settings;
  onClose: () => void;
}) {
  const [date, setDate] = useState(today());
  const [reason, setReason] = useState("");
  const [by, setBy] = useState(treasurer(settings));
  return (
    <FormModal
      title={`Undo ${kindOf(entry).toLowerCase()} No. ${entry.id}`}
      submit="Undo this entry"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.reverseEntry(entry.id, date, reason, by);
        done("The entry was undone.");
      }}
    >
      <Text size="sm">
        The entry stays in the journal. A second entry with opposite amounts cancels it out.
      </Text>
      <TextField
        label="Reason"
        placeholder="Typed the wrong amount"
        required
        data-autofocus
        value={reason}
        onChange={setReason}
      />
      <DateField label="Date" required value={date} onChange={setDate} />
      <TextField label="Recorded by" required value={by} onChange={setBy} />
    </FormModal>
  );
}

export const treasurer = (s: Settings) =>
  s.officers.find((o) => o.role === "treasurer")?.fullName ?? "";

function IncomeModal({ settings, onClose }: { settings: Settings; onClose: () => void }) {
  const cash = settings.locations.find((l) => l.kind === "cash_on_hand");
  const [category, setCategory] = useState<string | null>(null);
  const [location, setLocation] = useState<string | null>(cash ? String(cash.id) : null);
  const [amount, setAmount] = useState<number | null>(null);
  const [date, setDate] = useState(today());
  const [reference, setReference] = useState("");
  const [receipt, setReceipt] = useState("");
  const [payer, setPayer] = useState("");
  const next = useBooklets().data?.nextNo;
  const [rows, setRows] = useState<ShareRow[]>(() => [shareRow()]);
  return (
    <FormModal
      title="Record income"
      submit="Record income"
      size="xl"
      onClose={onClose}
      onSubmit={async () => {
        if (!amount) throw new Error("Type the amount received.");
        await api.recordIncome({
          categoryId: Number(category),
          locationId: Number(location),
          amount,
          date,
          reference,
          receiptNo: receipt,
          payer,
          shares: toShares(rows),
        });
        done(`${php(amount)} recorded.`);
      }}
    >
      <Group grow align="flex-start">
        <Select
          label="Category"
          required
          data-autofocus
          data={settings.categories.map((c) => ({ value: String(c.id), label: c.name }))}
          value={category}
          onChange={setCategory}
        />
        <Select
          label="Received in"
          required
          allowDeselect={false}
          data={settings.locations
            .filter((l) => l.kind !== "petty_cash")
            .map((l) => ({ value: String(l.id), label: l.name }))}
          value={location}
          onChange={setLocation}
        />
      </Group>
      <Group grow align="flex-start">
        <MoneyField label="Amount" required value={amount} onChange={setAmount} />
        <DateField label="Date" required value={date} onChange={setDate} />
      </Group>
      <Group grow align="flex-start">
        <TextField
          label="Receipt number"
          description={
            next ? `Next in the booklet: ${next}` : "If a page of a receipt booklet was written"
          }
          inputWrapperOrder={["label", "input", "description"]}
          value={receipt}
          onChange={setReceipt}
        />
        <TextField
          label="Paid by"
          description="As written on the receipt"
          inputWrapperOrder={["label", "input", "description"]}
          required={receipt.trim() !== ""}
          value={payer}
          onChange={setPayer}
        />
        <TextField
          label="Reference"
          description="Slip or other number"
          inputWrapperOrder={["label", "input", "description"]}
          required={receipt.trim() === ""}
          value={reference}
          onChange={setReference}
        />
      </Group>
      <Text size="sm" fw={600} mt="xs">
        Which funds it belongs to
      </Text>
      <ShareEditor funds={settings.funds} rows={rows} onChange={setRows} total={amount ?? 0} />
    </FormModal>
  );
}

function TransferModal({ settings, onClose }: { settings: Settings; onClose: () => void }) {
  const first = (kind: string) => usualPlace(settings.locations.filter((l) => l.kind === kind));
  const [from, setFrom] = useState(first("cash_on_hand"));
  const [to, setTo] = useState(first("bank"));
  const [amount, setAmount] = useState<number | null>(null);
  const [date, setDate] = useState(today());
  const [reference, setReference] = useState("");
  const places = (into: boolean) =>
    settings.locations
      .filter((l) => !into || l.kind !== "petty_cash")
      .map((l) => ({ value: String(l.id), label: l.name }));
  return (
    <FormModal
      title="Deposit or withdraw"
      submit="Record"
      onClose={onClose}
      onSubmit={async () => {
        if (!amount) throw new Error("Type the amount moved.");
        await api.transfer({
          fromLocation: Number(from),
          toLocation: Number(to),
          amount,
          date,
          reference,
        });
        done(`${php(amount)} moved.`);
      }}
    >
      <Text size="sm">
        Moves money between places. No fund's balance changes. To withdraw for an expense, use that
        expense's own page. To fill Petty Cash, use the Petty Cash page.
      </Text>
      <Group grow>
        <Select
          label="From"
          required
          allowDeselect={false}
          data={places(false)}
          value={from}
          onChange={setFrom}
        />
        <Select
          label="To"
          required
          allowDeselect={false}
          data={places(true)}
          value={to}
          onChange={setTo}
        />
      </Group>
      <Group grow>
        <MoneyField label="Amount" required data-autofocus value={amount} onChange={setAmount} />
        <DateField label="Date" required value={date} onChange={setDate} />
      </Group>
      <TextField label="Slip number" value={reference} onChange={setReference} />
    </FormModal>
  );
}

export function OpeningModal({ onClose }: { onClose: () => void }) {
  const settings = useSettings();
  const day = today();
  const overview = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) });
  const s = settings.data;
  if (!s || !overview.data) return null;
  return <OpeningForm settings={s} already={overview.data.hasOpeningBalances} onClose={onClose} />;
}

function OpeningForm({
  settings: s,
  already,
  onClose,
}: {
  settings: Settings;
  already: boolean;
  onClose: () => void;
}) {
  const [date, setDate] = useState(s.semester.startsOn);
  const [cells, setCells] = useState<Record<string, number | null>>({});
  const at = (fund: number, place: number) => cells[`${fund}:${place}`] ?? null;
  const total = sum(Object.values(cells));
  return (
    <FormModal
      title="Opening balances"
      submit="Save opening balances"
      size="xl"
      onClose={onClose}
      disabled={already || total === 0}
      onSubmit={async () => {
        await api.openingBalances({
          date,
          lines: s.funds.flatMap((f) =>
            s.locations.flatMap((l) => {
              const amount = at(f.id, l.id);
              return amount ? [{ fundId: f.id, locationId: l.id, amount }] : [];
            }),
          ),
        });
        done(`Opening balances of ${php(total)} saved.`);
      }}
    >
      {already ? (
        <Alert>
          Opening balances are already recorded. To correct them, undo that entry in the journal and
          enter them again.
        </Alert>
      ) : (
        <Stack gap="sm">
          <Text size="sm">
            For each fund, type how much is in each place. Count the cash and check the passbook
            first. Leave the rest blank.
          </Text>
          <DateField label="As of" required w={200} value={date} onChange={setDate} />
          <Table verticalSpacing={4}>
            <Table.Thead>
              <Table.Tr>
                <Table.Th>Fund</Table.Th>
                {s.locations.map((l) => (
                  <Table.Th key={l.id} ta="right">
                    {l.name}
                  </Table.Th>
                ))}
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {s.funds.map((f) => (
                <Table.Tr key={f.id}>
                  <Table.Td>{f.name}</Table.Td>
                  {s.locations.map((l) => (
                    <Table.Td key={l.id}>
                      <MoneyField
                        size="xs"
                        aria-label={`${f.name} in ${l.name}`}
                        value={at(f.id, l.id)}
                        onChange={(v) => setCells((c) => ({ ...c, [`${f.id}:${l.id}`]: v }))}
                      />
                    </Table.Td>
                  ))}
                </Table.Tr>
              ))}
            </Table.Tbody>
            <Table.Tfoot>
              <Table.Tr>
                <Table.Th>Total {php(total)}</Table.Th>
                {s.locations.map((l) => (
                  <Table.Th key={l.id} ta="right">
                    <Money value={sum(s.funds.map((f) => at(f.id, l.id)))} />
                  </Table.Th>
                ))}
              </Table.Tr>
            </Table.Tfoot>
          </Table>
        </Stack>
      )}
    </FormModal>
  );
}
