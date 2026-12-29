// SPDX-License-Identifier: GPL-3.0-or-later
// The books beside the real thing: cash counts, passbook checks, and what the
// bank added or took.

import {
  Alert,
  Anchor,
  Button,
  Checkbox,
  Group,
  SegmentedControl,
  Select,
  Stack,
  Table,
  Text,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type BankKind, type Check, type CheckedPlace, type Settings } from "../api";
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
  Panel,
  showDate,
  TextField,
  today,
  useClosed,
  useSettings,
} from "../ui";
import { CashCount, type CashCounted, NOTHING } from "./EnrollmentForms";
import { KINDS, treasurer } from "./Journal";

type Dialog =
  { act: "check"; place: CheckedPlace } | { act: "bank" } | { act: "see"; check: Check } | null;

export function Counts() {
  const query = useQuery({ queryKey: ["checks"], queryFn: api.checks });
  const settings = useSettings().data;
  const closed = useClosed();
  const [dialog, setDialog] = useState<Dialog>(null);
  const close = () => setDialog(null);
  const banks = settings?.locations.filter((l) => l.kind === "bank") ?? [];
  return (
    <>
      <PageTitle title="Cash and passbook">
        {banks.length > 0 && (
          <Button onClick={() => setDialog({ act: "bank" })}>Record interest or a charge</Button>
        )}
      </PageTitle>
      <Loaded query={query}>
        {({ places, checks }) => (
          <Stack gap="md">
            <Panel title="Where the money is">
              <Table verticalSpacing="sm">
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Place</Table.Th>
                    <Table.Th ta="right">In the books</Table.Th>
                    <Table.Th>Last checked</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {places.map((p) => (
                    <Table.Tr key={p.locationId}>
                      <Table.Td>{p.name}</Table.Td>
                      <Table.Td ta="right">
                        <Money value={p.balance} />
                      </Table.Td>
                      <Table.Td>
                        <Checked place={p} />
                      </Table.Td>
                      <Table.Td ta="right">
                        {!closed && (
                          <Button
                            size="compact-sm"
                            variant="light"
                            aria-label={`${p.kind === "bank" ? "Check the passbook of" : "Count"} ${p.name}`}
                            onClick={() => setDialog({ act: "check", place: p })}
                          >
                            {p.kind === "bank" ? "Check the passbook" : "Count the cash"}
                          </Button>
                        )}
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Panel>
            <Panel title="Counts and passbook checks" note="this semester">
              <Table verticalSpacing="sm">
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Date</Table.Th>
                    <Table.Th>Place</Table.Th>
                    <Table.Th ta="right">In the books</Table.Th>
                    <Table.Th ta="right">Found</Table.Th>
                    <Table.Th>Result</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {checks.length === 0 && (
                    <Empty columns={6}>
                      {closed
                        ? "Nothing else was checked. The last count is on the Semesters page."
                        : "Nothing is counted or checked yet."}
                    </Empty>
                  )}
                  {checks.map((c) => (
                    <Table.Tr key={c.id}>
                      <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(c.date)}</Table.Td>
                      <Table.Td>
                        {c.place}
                        <Text size="xs" c="dimmed">
                          by {c.by}
                        </Text>
                      </Table.Td>
                      <Table.Td ta="right">
                        <Money value={c.expected} />
                      </Table.Td>
                      <Table.Td ta="right">
                        <Money value={c.found} />
                        {c.pending !== 0 && (
                          <Text size="xs" c="dimmed">
                            {php(c.pending)} not in the passbook yet
                          </Text>
                        )}
                      </Table.Td>
                      <Table.Td>
                        <Result difference={c.difference} />
                        {c.note && (
                          <Text size="xs" c="dimmed">
                            {c.note}
                          </Text>
                        )}
                      </Table.Td>
                      <Table.Td ta="right">
                        {(c.pieces.length > 0 || !closed) && (
                          <Button
                            size="compact-xs"
                            variant="subtle"
                            aria-label={`Open the check of ${c.place}, ${showDate(c.date)}`}
                            onClick={() => setDialog({ act: "see", check: c })}
                          >
                            Open
                          </Button>
                        )}
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Panel>
          </Stack>
        )}
      </Loaded>
      {settings &&
        dialog?.act === "check" &&
        (dialog.place.kind === "bank" ? (
          <PassbookModal
            place={dialog.place}
            settings={settings}
            onBank={() => setDialog({ act: "bank" })}
            onClose={close}
          />
        ) : (
          <CountModal place={dialog.place} settings={settings} onClose={close} />
        ))}
      {settings && dialog?.act === "bank" && <BankModal settings={settings} onClose={close} />}
      {dialog?.act === "see" && <SeeModal check={dialog.check} onClose={close} />}
    </>
  );
}

function Result({ difference: d }: { difference: number }) {
  if (d === 0) return <Chip tone="good">Exact</Chip>;
  return (
    <Chip tone="bad">
      {php(Math.abs(d))} {d > 0 ? "over" : "short"}
    </Chip>
  );
}

function Checked({ place: p }: { place: CheckedPlace }) {
  if (!p.checked) {
    return p.balance === 0 ? <Chip>Empty</Chip> : <Chip tone="warn">Not since its last entry</Chip>;
  }
  const { found, pending, expected, date } = p.checked;
  return (
    <Group gap="xs">
      <Text span size="sm">
        {showDate(date)}
      </Text>
      <Result difference={found + pending - expected} />
    </Group>
  );
}

const useSheet = (location: number, date: string) =>
  useQuery({
    queryKey: ["check", location, date],
    queryFn: () => api.checkSheet(location, date),
    enabled: date !== "",
    placeholderData: (old) => old,
  });

/** What was found beside the books, and room to say why they differ. */
function Difference({
  difference: d,
  note,
  onNote,
  children,
}: {
  difference: number;
  note: string;
  onNote: (note: string) => void;
  children: React.ReactNode;
}) {
  if (d === 0) return <Alert color="teal">It matches the books.</Alert>;
  return (
    <>
      <Alert color="orange" title={`${php(Math.abs(d))} ${d > 0 ? "over" : "short"}`}>
        <Text size="sm">{children}</Text>
      </Alert>
      <TextField
        label="Why it differs"
        description="Prints on the Statement of Cash Flows"
        required
        value={note}
        onChange={onNote}
      />
    </>
  );
}

interface CheckProps {
  place: CheckedPlace;
  settings: Settings;
  onClose: () => void;
}

function CountModal({ place, settings, onClose }: CheckProps) {
  const [date, setDate] = useState(today());
  const [{ cash, pieces }, setCount] = useState<CashCounted>(NOTHING);
  const [by, setBy] = useState(treasurer(settings));
  const [note, setNote] = useState("");
  const sheet = useSheet(place.locationId, date).data;
  return (
    <FormModal
      title={`Count the cash in ${place.name}`}
      submit="Save the count"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        if (cash === null) throw new Error("Count the cash and enter it. Type 0 when it is empty.");
        await api.saveCheck({
          locationId: place.locationId,
          date,
          found: cash,
          by,
          note,
          pieces,
          pending: [],
        });
        done("Count saved.");
      }}
    >
      <Group grow align="flex-start">
        <DateField label="Date" required value={date} onChange={setDate} />
        <TextField label="Counted by" required value={by} onChange={setBy} />
      </Group>
      <CashCount onChange={setCount} />
      <div className="bill">
        <div className="row">
          <span>In the books at the end of that day</span>
          {sheet ? <Money value={sheet.expected} /> : <span>…</span>}
        </div>
        <div className="row total">
          <span>Counted</span>
          <span>{cash === null ? "Not yet" : <Money value={cash} />}</span>
        </div>
      </div>
      {cash !== null && sheet && (
        <Difference difference={cash - sheet.expected} note={note} onNote={setNote}>
          First look for income, a deposit or a release that is not recorded yet. A count never
          changes the books.
        </Difference>
      )}
    </FormModal>
  );
}

function PassbookModal({ place, settings, onBank, onClose }: CheckProps & { onBank: () => void }) {
  const [date, setDate] = useState(today());
  const [balance, setBalance] = useState<number | null>(null);
  const [by, setBy] = useState(treasurer(settings));
  const [note, setNote] = useState("");
  /** What was ticked or unticked by hand. */
  const [marks, setMarks] = useState<Record<number, boolean>>({});
  const sheet = useSheet(place.locationId, date).data;
  const waiting = (sheet?.lines ?? []).filter((l) => marks[l.entryId] ?? l.waiting);
  const pending = sum(waiting.map((l) => l.amount));
  return (
    <FormModal
      title={`Check the passbook of ${place.name}`}
      submit="Save the check"
      size="xl"
      onClose={onClose}
      onSubmit={async () => {
        if (balance === null) throw new Error("Type the balance that the passbook shows.");
        await api.saveCheck({
          locationId: place.locationId,
          date,
          found: balance,
          by,
          note,
          pieces: [],
          pending: waiting.map((l) => l.entryId),
        });
        done("Passbook check saved.");
      }}
    >
      <Text size="sm">
        Have the passbook updated at the bank first. Interest, tax and charges that it shows are
        recorded on their own.{" "}
        <Anchor component="button" type="button" size="sm" onClick={onBank}>
          Record interest or a charge
        </Anchor>
      </Text>
      <Group grow align="flex-start">
        <DateField label="Date of the passbook balance" required value={date} onChange={setDate} />
        <MoneyField
          label="Balance in the passbook"
          required
          data-autofocus
          value={balance}
          onChange={setBalance}
        />
        <TextField label="Checked by" required value={by} onChange={setBy} />
      </Group>
      {sheet && (
        <>
          <Text size="sm" fw={600} mt="xs">
            {sheet.lastCheck
              ? `Recorded since the check of ${showDate(sheet.lastCheck)}`
              : "Recorded in this account"}
          </Text>
          <Text size="sm" c="dimmed">
            Tick what the passbook does not show yet, such as a deposit made after it was updated.
          </Text>
          <div style={{ maxHeight: 260, overflowY: "auto" }}>
            <Table verticalSpacing={6}>
              <Table.Tbody>
                {sheet.lines.length === 0 && <Empty columns={3}>Nothing new.</Empty>}
                {sheet.lines.map((l) => (
                  <Table.Tr key={l.entryId}>
                    <Table.Td>
                      <Checkbox
                        label={`${KINDS[l.kind] ?? l.kind}${l.project ? `, ${l.project}` : ""}`}
                        description={[showDate(l.date), l.reference && `Ref. ${l.reference}`]
                          .filter(Boolean)
                          .join(", ")}
                        checked={marks[l.entryId] ?? l.waiting}
                        onChange={(e) => {
                          const on = e.currentTarget.checked;
                          setMarks((m) => ({ ...m, [l.entryId]: on }));
                        }}
                      />
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={l.amount} />
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </div>
          <div className="bill">
            <div className="row">
              <span>In the books at the end of that day</span>
              <Money value={sheet.expected} />
            </div>
            <div className="row">
              <span>Not in the passbook yet</span>
              <Money value={pending} />
            </div>
            <div className="row total">
              <span>The passbook should show</span>
              <Money value={sheet.expected - pending} />
            </div>
          </div>
          {balance !== null && (
            <Difference
              difference={balance + pending - sheet.expected}
              note={note}
              onNote={setNote}
            >
              Look for interest, tax or a charge that is not recorded yet. A check never changes the
              books.
            </Difference>
          )}
        </>
      )}
    </FormModal>
  );
}

const TYPES: { value: BankKind; label: string }[] = [
  { value: "interest", label: "Interest" },
  { value: "tax", label: "Withholding tax" },
  { value: "charge", label: "Bank charge" },
];

function BankModal({ settings, onClose }: { settings: Settings; onClose: () => void }) {
  const banks = settings.locations.filter((l) => l.kind === "bank");
  const usual = (kind: BankKind) => {
    const code = kind === "interest" ? "INCOME" : "MISC";
    const fund = settings.funds.find((f) => f.code === code);
    return fund ? String(fund.id) : null;
  };
  const [bank, setBank] = useState(banks[0] ? String(banks[0].id) : null);
  const [kind, setKind] = useState<BankKind>("interest");
  const [fund, setFund] = useState(usual("interest"));
  const [amount, setAmount] = useState<number | null>(null);
  const [date, setDate] = useState(today());
  const [reference, setReference] = useState("");
  return (
    <FormModal
      title="Record interest or a charge"
      submit="Record"
      onClose={onClose}
      onSubmit={async () => {
        if (!amount) throw new Error("Type the amount as the passbook shows it.");
        if (!fund) throw new Error("Choose the fund.");
        await api.recordBank({
          locationId: Number(bank),
          kind,
          fundId: Number(fund),
          amount,
          date,
          reference,
        });
        done(`${php(amount)} recorded.`);
      }}
    >
      <SegmentedControl
        aria-label="What the bank did"
        data={TYPES}
        value={kind}
        onChange={(v) => {
          setKind(v as BankKind);
          setFund(usual(v as BankKind));
        }}
      />
      {banks.length > 1 && (
        <Select
          label="Account"
          required
          allowDeselect={false}
          data={banks.map((l) => ({ value: String(l.id), label: l.name }))}
          value={bank}
          onChange={setBank}
        />
      )}
      <Group grow align="flex-start">
        <MoneyField label="Amount" required data-autofocus value={amount} onChange={setAmount} />
        <DateField label="Date in the passbook" required value={date} onChange={setDate} />
      </Group>
      <Select
        label={kind === "interest" ? "Fund it goes to" : "Fund it is taken from"}
        required
        allowDeselect={false}
        data={settings.funds.map((f) => ({ value: String(f.id), label: f.name }))}
        value={fund}
        onChange={setFund}
      />
      <TextField
        label="Reference"
        placeholder="Passbook line or code"
        value={reference}
        onChange={setReference}
      />
      <Text size="sm" c="dimmed">
        A mistake can be undone in Income and deposits.
      </Text>
    </FormModal>
  );
}

function SeeModal({ check: c, onClose }: { check: Check; onClose: () => void }) {
  return (
    <FormModal
      title={`${c.place}, ${showDate(c.date)}`}
      submit="Remove this check"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.removeCheck(c.id);
        done("The check was removed.");
      }}
    >
      {c.pieces.length > 0 && (
        <div className="bill">
          {c.pieces.map(([value, n]) => (
            <div className="row" key={value}>
              <span>
                {n} of {php(value)}
              </span>
              <Money value={value * n} />
            </div>
          ))}
          <div className="row total">
            <span>Counted</span>
            <Money value={c.found} />
          </div>
        </div>
      )}
      <Text size="sm">
        A saved check can't be edited. If it was typed wrong, remove it and check again. The
        activity log keeps both.
      </Text>
    </FormModal>
  );
}
