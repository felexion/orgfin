// SPDX-License-Identifier: GPL-3.0-or-later
// Petty cash: what a resolution put in the box, and the vouchers that spend it.

import { Alert, Anchor, Button, Card, Group, Select, Stack, Table, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import {
  api,
  type PettyCash as Box,
  type Issued,
  type PettyFunding,
  type PettyVoucher,
  type Settings,
} from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  done,
  Empty,
  FormModal,
  Loaded,
  later,
  Money,
  MoneyField,
  nextKey,
  PageTitle,
  Panel,
  ShareEditor,
  Stats,
  shareRow,
  showDate,
  TextField,
  today,
  toShares,
  useClosed,
  useSettings,
  useSorted,
} from "../ui";
import { ReceiptNo } from "./Acknowledgement";
import { DocumentButtons } from "./Documents";
import { useSigners } from "./ExpenseSteps";
import { Files } from "./Files";
import { treasurer } from "./Journal";
import { MadeModal } from "./Papers";
import { useResolutions } from "./Resolutions";

export const usePettyCash = () => useQuery({ queryKey: ["petty"], queryFn: api.pettyCash });

export function PettyCash({ open, go }: { open: number | undefined; go: Go }) {
  const query = usePettyCash();
  const settings = useSettings().data;
  const found = query.data?.vouchers.find((v) => v.id === open);
  if (settings && found) return <VoucherPage voucher={found} settings={settings} go={go} />;
  return (
    <Loaded query={query}>
      {(box) => (settings ? <BoxPage box={box} settings={settings} go={go} /> : null)}
    </Loaded>
  );
}

type Dialog = "voucher" | "fund" | "back" | "remind" | PettyFunding | Issued | null;

function BoxPage({ box, settings, go }: { box: Box; settings: Settings; go: Go }) {
  const closed = useClosed();
  const [dialog, setDialog] = useState<Dialog>(null);
  const close = () => setDialog(null);
  const started = box.funds.length > 0;
  const fund = (id: number) => settings.funds.find((f) => f.id === id)?.name ?? "";
  const order = useSorted("petty", {
    number: (v: PettyVoucher) => v.number,
    date: (v) => v.date,
    payee: (v) => v.payee,
    amount: (v) => v.total,
  });
  return (
    <>
      <PageTitle title="Petty Cash">
        {box.location && (
          <>
            <Button variant="default" onClick={() => setDialog("fund")}>
              {started ? "Refill" : "Set up petty cash"}
            </Button>
            {started && (
              <Button disabled={box.budget <= 0} onClick={() => setDialog("voucher")}>
                New voucher
              </Button>
            )}
          </>
        )}
      </PageTitle>
      <Stack gap="md">
        {!box.location && (
          <Alert>
            Add Petty Cash as a place for money first.{" "}
            <Anchor component="button" size="sm" onClick={() => go("settings")}>
              Open Settings
            </Anchor>
          </Alert>
        )}
        {box.location && !started && (
          <Alert>
            Petty cash pays for small things without a resolution for each. One resolution sets the
            amount and names the fund it comes from.
          </Alert>
        )}
        {!closed && box.refill && (
          <Alert color="yellow" title="Time to refill">
            {php(box.budget)} is left to spend. A resolution allows the refill.
          </Alert>
        )}
        {!closed && box.loose > 0 && (
          <Alert color="yellow">
            {php(box.loose)} in Petty Cash is not covered by a resolution this semester, so no
            voucher can use it. The next resolution uses this cash first. You can also move it out
            in Income and deposits.
          </Alert>
        )}
        <Stats
          items={[
            [`Held in ${box.location ?? "Petty Cash"}`, php(box.balance)],
            ["Left to spend", php(box.budget)],
            [
              "Remind me at or below",
              <Group key="remind" gap="xs">
                {box.low === null ? "Off" : php(box.low)}
                {!closed && (
                  <Button size="compact-xs" variant="subtle" onClick={() => setDialog("remind")}>
                    Change
                  </Button>
                )}
              </Group>,
            ],
          ]}
        />
        <Panel title="Vouchers">
          <Table verticalSpacing="sm" highlightOnHover>
            <Table.Thead>
              <Table.Tr>
                {order.head({ number: "PCV No.", date: "Date" })}
                {order.head({ payee: "Received by" })}
                {order.head({ amount: "Amount" }, { ta: "right" })}
                <Table.Th>Receipts</Table.Th>
                <Table.Th />
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {box.vouchers.length === 0 && <Empty columns={5}>No voucher is issued yet.</Empty>}
              {order.rows(box.vouchers).map((v) => (
                <Table.Tr key={v.id}>
                  <Table.Td>
                    <Anchor
                      component="button"
                      size="sm"
                      ta="left"
                      onClick={() => go("petty", v.id)}
                    >
                      {v.number}
                    </Anchor>
                    <Text size="xs" c="dimmed">
                      {showDate(v.date)}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    {v.payee}
                    <Text size="xs" c="dimmed">
                      {v.purpose}
                    </Text>
                  </Table.Td>
                  <Table.Td ta="right" td={v.voidedOn ? "line-through" : undefined}>
                    <Money value={v.total} />
                  </Table.Td>
                  <Table.Td>
                    <Attached voucher={v} />
                  </Table.Td>
                  <Table.Td>
                    <DocumentButtons small id={v.documentId} number={v.number} what="voucher" />
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Panel>
        <div className="grid2">
          <Panel title="Budget by fund">
            <Table>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Fund</Table.Th>
                  <Table.Th ta="right">Put in</Table.Th>
                  <Table.Th ta="right">Spent</Table.Th>
                  <Table.Th ta="right">Left</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {!started && <Empty columns={4}>No fund has petty cash yet.</Empty>}
                {box.funds.map((f) => (
                  <Table.Tr key={f.fundId}>
                    <Table.Td>{f.fund}</Table.Td>
                    <Table.Td ta="right">
                      <Money value={f.allocated} />
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={f.spent} />
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={f.remaining} />
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Panel>
          <Panel
            title="Refills and returns"
            note={
              !closed && box.budget > 0 ? (
                <Button size="compact-xs" variant="subtle" onClick={() => setDialog("back")}>
                  Give cash back
                </Button>
              ) : undefined
            }
          >
            <Table>
              <Table.Tbody>
                {box.fundings.length === 0 && <Empty columns={3}>Nothing was put in yet.</Empty>}
                {box.fundings.map((f) => (
                  <Table.Tr key={f.id}>
                    <Table.Td>
                      {f.amount < 0 ? "Given back" : "Put in"} {f.undone && <Chip>Undone</Chip>}
                      <Text size="xs" c="dimmed">
                        {showDate(f.date)}, Resolution No. {f.resolution}
                      </Text>
                      <Text size="xs" c="dimmed">
                        {f.funds.map((s) => fund(s.fundId)).join(", ")}
                      </Text>
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={f.amount} />
                    </Table.Td>
                    <Table.Td ta="right">
                      {!closed && !f.undone && (
                        <Button
                          size="compact-xs"
                          variant="subtle"
                          color="red"
                          aria-label={`Undo ${php(f.amount)} of ${showDate(f.date)}`}
                          onClick={() => setDialog(f)}
                        >
                          Undo
                        </Button>
                      )}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Panel>
        </div>
      </Stack>
      {dialog === "fund" && <FundModal box={box} settings={settings} onClose={close} />}
      {dialog === "back" && <GiveBackModal box={box} settings={settings} onClose={close} />}
      {dialog === "remind" && <RemindModal low={box.low} onClose={close} />}
      {dialog === "voucher" && (
        <VoucherModal box={box} settings={settings} onClose={close} onMade={setDialog} />
      )}
      {dialog && typeof dialog === "object" && "documentId" in dialog && (
        <MadeModal title="Petty Cash Voucher" paper={dialog} what="voucher" onClose={close}>
          <Text size="sm">
            Print it for the three signatures. Then open the voucher here to attach its receipts.
          </Text>
        </MadeModal>
      )}
      {dialog && typeof dialog === "object" && "resolution" in dialog && (
        <UndoModal funding={dialog} settings={settings} onClose={close} />
      )}
    </>
  );
}

/** Whether a voucher has something to back it up. */
function Attached({ voucher: v }: { voucher: PettyVoucher }) {
  if (v.voidedOn) return <Chip tone="bad">Void</Chip>;
  if (v.files) return <Chip tone="good">{v.files === 1 ? "1 file" : `${v.files} files`}</Chip>;
  return <Chip tone="warn">To attach</Chip>;
}

function VoucherPage({
  voucher: v,
  settings,
  go,
}: {
  voucher: PettyVoucher;
  settings: Settings;
  go: Go;
}) {
  const closed = useClosed();
  const [voiding, setVoiding] = useState(false);
  return (
    <>
      <PageTitle title="Petty Cash" />
      <Anchor component="button" size="sm" onClick={() => go("petty")}>
        All petty cash
      </Anchor>
      <Stack gap="lg" mt="xs">
        <Group justify="space-between" align="flex-start">
          <div>
            <Text component="h2" fz={26} m={0} ff="var(--serif)" fw={400}>
              {v.purpose}
            </Text>
            <Group gap="xs" mt={4}>
              <Attached voucher={v} />
              <Text size="sm" className="num">
                {v.number}
              </Text>
            </Group>
          </div>
          <Text fz={28} fw={700}>
            <Money value={v.total} />
          </Text>
        </Group>
        {v.voidedOn && (
          <Alert color="red" title={`Void since ${showDate(v.voidedOn)}`}>
            {v.voidReason}
          </Alert>
        )}
        <Card withBorder>
          <Stack gap="sm" align="flex-start">
            <Text size="sm">
              {v.payee} received the cash on {showDate(v.date)}, from the {v.fund}.
            </Text>
            <Group gap="xs">
              <DocumentButtons id={v.documentId} number={v.number} what="voucher" />
              {!closed && !v.voidedOn && (
                <Button variant="subtle" color="red" onClick={() => setVoiding(true)}>
                  Void this voucher
                </Button>
              )}
            </Group>
          </Stack>
        </Card>
        <div className="grid2">
          <Panel title="Particulars">
            <Table>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>What it is for</Table.Th>
                  <Table.Th>Receipt no.</Table.Th>
                  <Table.Th ta="right">Amount</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {v.lines.map((l) => (
                  <Table.Tr key={l.id}>
                    <Table.Td>{l.particulars}</Table.Td>
                    <Table.Td>
                      <ReceiptNo line={l} date={v.date} fixed={v.voidedOn !== null} />
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={l.amount} />
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Panel>
          <Panel title="Receipts" pad>
            <Files target={{ voucher: v.id }} />
          </Panel>
        </div>
      </Stack>
      {voiding && <VoidModal voucher={v} settings={settings} onClose={() => setVoiding(false)} />}
    </>
  );
}

interface Props {
  box: Box;
  settings: Settings;
  onClose: () => void;
}

function FundModal({ box, settings, onClose }: Props) {
  const resolutions = useResolutions();
  const [resolution, setResolution] = useState<string | null>(null);
  const [date, setDate] = useState(today());
  const [amount, setAmount] = useState<number | null>(null);
  const [rows, setRows] = useState(() => [shareRow()]);
  const [from, setFrom] = useState<string | null>(null);
  const [reference, setReference] = useState("");
  const there = Math.min(box.loose, amount ?? 0);
  const move = (amount ?? 0) - there;
  const adopted = resolutions.data?.find((r) => String(r.id) === resolution)?.adoptedOn;
  return (
    <FormModal
      title={box.funds.length ? "Refill petty cash" : "Set up petty cash"}
      submit="Record it"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        if (!resolution) throw new Error("Choose the resolution.");
        if (!amount) throw new Error("Type the amount.");
        const funds = toShares(rows);
        if (sum(funds.map((f) => f.amount)) !== amount)
          throw new Error("The shares of the funds must add up to the amount.");
        await api.fundPettyCash({
          resolutionId: Number(resolution),
          date,
          funds,
          fromLocation: from ? Number(from) : null,
          reference,
        });
        done(`${php(amount)} added to petty cash.`);
      }}
    >
      <Text size="sm">
        The amount is set aside from each fund that the resolution names, and the cash moves to
        Petty Cash. The funds are charged only when a voucher spends it.
      </Text>
      <Select
        label="Resolution"
        required
        searchable
        data-autofocus
        data={(resolutions.data ?? []).map((r) => ({
          value: String(r.id),
          label: `No. ${r.number}: ${r.title}`,
        }))}
        value={resolution}
        onChange={setResolution}
        description={adopted && `Adopted ${showDate(adopted)}`}
        inputWrapperOrder={["label", "input", "description"]}
      />
      <Group grow align="flex-start">
        <MoneyField label="Amount" required value={amount} onChange={setAmount} />
        <DateField label="Date" required value={date} onChange={setDate} />
      </Group>
      <Text size="sm" fw={600}>
        Which funds it comes from
      </Text>
      <ShareEditor funds={settings.funds} rows={rows} onChange={setRows} total={amount ?? 0} />
      {there > 0 && (
        <Text size="sm">
          {php(there)} of this is already in Petty Cash
          {move > 0 ? `, so ${php(move)} moves there.` : ", so no cash moves."}
        </Text>
      )}
      {(move > 0 || !amount) && (
        <Group grow align="flex-start">
          <Select
            label="Take the cash from"
            required
            data={settings.locations
              .filter((l) => l.kind !== "petty_cash")
              .map((l) => ({ value: String(l.id), label: l.name }))}
            value={from}
            onChange={setFrom}
          />
          <TextField label="Withdrawal slip number" value={reference} onChange={setReference} />
        </Group>
      )}
    </FormModal>
  );
}

function GiveBackModal({ box, settings, onClose }: Props) {
  const places = settings.locations.filter((l) => l.kind !== "petty_cash");
  const [date, setDate] = useState(today());
  const [to, setTo] = useState<string | null>(places[0] ? String(places[0].id) : null);
  const [reference, setReference] = useState("");
  const left = box.funds.filter((f) => f.remaining > 0);
  const [amounts, setAmounts] = useState<Record<number, number | null>>(() =>
    Object.fromEntries(left.map((f) => [f.fundId, f.remaining])),
  );
  const total = sum(Object.values(amounts));
  return (
    <FormModal
      title="Give petty cash back"
      submit={`Give back ${php(total)}`}
      disabled={total <= 0}
      onClose={onClose}
      onSubmit={async () => {
        await api.giveBackPettyCash({
          date,
          funds: left.flatMap((f) => {
            const amount = amounts[f.fundId];
            return amount ? [{ fundId: f.fundId, amount }] : [];
          }),
          toLocation: Number(to),
          reference,
        });
        done(`${php(total)} given back.`);
      }}
    >
      <Text size="sm">
        Unspent cash leaves Petty Cash, and each fund can use its share for something else.
      </Text>
      {left.map((f) => (
        <MoneyField
          key={f.fundId}
          label={f.fund}
          description={`${php(f.remaining)} left`}
          value={amounts[f.fundId] ?? null}
          onChange={(v) => setAmounts((o) => ({ ...o, [f.fundId]: v }))}
        />
      ))}
      <Group grow align="flex-start">
        <Select
          label="Put it in"
          required
          allowDeselect={false}
          data={places.map((l) => ({ value: String(l.id), label: l.name }))}
          value={to}
          onChange={setTo}
        />
        <DateField label="Date" required value={date} onChange={setDate} />
      </Group>
      <TextField label="Deposit slip number" value={reference} onChange={setReference} />
    </FormModal>
  );
}

function RemindModal({ low, onClose }: { low: number | null; onClose: () => void }) {
  const [amount, setAmount] = useState(low);
  return (
    <FormModal
      title="Remind me to refill"
      submit="Save"
      onClose={onClose}
      onSubmit={() => api.setPettyCashReminder(amount)}
    >
      <Text size="sm">
        The Overview reminds you once this much or less is left to spend. Leave it blank for no
        reminder.
      </Text>
      <MoneyField label="Amount" data-autofocus value={amount} onChange={setAmount} />
    </FormModal>
  );
}

interface Line {
  key: number;
  particulars: string;
  reference: string;
  amount: number | null;
}

const blank = (): Line => ({ key: nextKey(), particulars: "", reference: "", amount: null });

function VoucherModal({
  box,
  settings,
  onClose,
  onMade,
}: Props & { onMade: (paper: Issued) => void }) {
  const funds = box.funds.filter((f) => f.remaining > 0);
  const [date, setDate] = useState(today());
  const [payee, setPayee] = useState("");
  const [purpose, setPurpose] = useState("");
  const [fund, setFund] = useState<string | null>(funds[0] ? String(funds[0].fundId) : null);
  const [lines, setLines] = useState<Line[]>(() => [blank()]);
  const { fields, people } = useSigners(settings, ["treasurer", "president"]);
  const total = sum(lines.map((l) => l.amount));
  const left = funds.find((f) => String(f.fundId) === fund)?.remaining ?? 0;
  const change = (key: number, part: Partial<Line>) =>
    setLines((o) => o.map((l) => (l.key === key ? { ...l, ...part } : l)));
  return (
    <FormModal
      title="New petty cash voucher"
      submit="Issue the voucher"
      size="xl"
      disabled={total > left}
      onClose={onClose}
      onSubmit={async () => {
        const paper = await api.issuePcv(
          {
            date,
            purpose,
            payee,
            fundId: Number(fund),
            lines: lines.map(({ particulars, reference, amount }) => ({
              particulars,
              reference,
              amount: amount ?? 0,
            })),
          },
          people,
        );
        onMade(paper);
        return false;
      }}
    >
      <Text size="sm">
        The voucher gets the next number, and the amount leaves Petty Cash and its fund. A mistake
        is fixed by voiding it.
      </Text>
      <Group grow align="flex-start">
        <TextField
          label="Who receives the cash"
          required
          data-autofocus
          value={payee}
          onChange={setPayee}
        />
        <DateField label="Date" required value={date} onChange={setDate} />
        <Select
          label="Fund"
          required
          allowDeselect={false}
          data={funds.map((f) => ({ value: String(f.fundId), label: f.fund }))}
          value={fund}
          onChange={setFund}
          description={`${php(left)} left to spend`}
          inputWrapperOrder={["label", "input", "description"]}
        />
      </Group>
      <TextField label="Purpose" required value={purpose} onChange={setPurpose} />
      <Table verticalSpacing={4} withRowBorders={false}>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Particulars</Table.Th>
            <Table.Th w={160}>Receipt no., if any</Table.Th>
            <Table.Th w={150} ta="right">
              Amount
            </Table.Th>
            <Table.Th w={90} />
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {lines.map((l, i) => (
            <Table.Tr key={l.key}>
              <Table.Td>
                <TextField
                  aria-label={`Particulars ${i + 1}`}
                  required
                  value={l.particulars}
                  onChange={(particulars) => change(l.key, { particulars })}
                />
              </Table.Td>
              <Table.Td>
                <TextField
                  aria-label={`Receipt number ${i + 1}`}
                  value={l.reference}
                  onChange={(reference) => change(l.key, { reference })}
                />
              </Table.Td>
              <Table.Td>
                <MoneyField
                  aria-label={`Amount ${i + 1}`}
                  required
                  value={l.amount}
                  onChange={(amount) => change(l.key, { amount })}
                />
              </Table.Td>
              <Table.Td>
                <Button
                  variant="subtle"
                  color="gray"
                  size="compact-sm"
                  disabled={lines.length === 1}
                  aria-label={`Remove line ${i + 1}`}
                  onClick={() => setLines((o) => o.filter((x) => x.key !== l.key))}
                >
                  Remove
                </Button>
              </Table.Td>
            </Table.Tr>
          ))}
          <Table.Tr>
            <Table.Td>
              <Button variant="light" size="xs" onClick={() => setLines((o) => [...o, blank()])}>
                Add a line
              </Button>
            </Table.Td>
            <Table.Th ta="right">Total</Table.Th>
            <Table.Th ta="right" pr="lg">
              <Money value={total} />
            </Table.Th>
            <Table.Td />
          </Table.Tr>
        </Table.Tbody>
      </Table>
      {total > left && (
        <Alert color="red">
          This is {php(total - left)} more than what is left. Refill petty cash first, or use a DV.
        </Alert>
      )}
      {fields}
    </FormModal>
  );
}

/** Asks why, when and who, for something that is taken back. */
function useReason(settings: Settings, after: string) {
  const [date, setDate] = useState(later(today(), after));
  const [reason, setReason] = useState("");
  const [by, setBy] = useState(treasurer(settings));
  const fields = (
    <>
      <TextField label="Reason" required data-autofocus value={reason} onChange={setReason} />
      <DateField label="Date" required value={date} onChange={setDate} />
      <TextField label="Recorded by" required value={by} onChange={setBy} />
    </>
  );
  return { date, reason, by, fields };
}

function VoidModal({
  voucher: v,
  settings,
  onClose,
}: {
  voucher: PettyVoucher;
  settings: Settings;
  onClose: () => void;
}) {
  const { date, reason, by, fields } = useReason(settings, v.date);
  return (
    <FormModal
      title={`Void ${v.number}`}
      submit="Void the voucher"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.voidPcv(v.id, date, reason, by);
        done("The voucher is void.");
      }}
    >
      <Text size="sm">
        {php(v.total)} goes back to Petty Cash and to its fund, so do this only if the cash itself
        is back. The number stays used.
      </Text>
      {fields}
    </FormModal>
  );
}

function UndoModal({
  funding: f,
  settings,
  onClose,
}: {
  funding: PettyFunding;
  settings: Settings;
  onClose: () => void;
}) {
  const { date, reason, by, fields } = useReason(settings, f.date);
  return (
    <FormModal
      title={f.amount < 0 ? "Undo this return" : "Undo this refill"}
      submit="Undo it"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.undoPettyCash(f.id, date, reason, by);
        done("It was undone.");
      }}
    >
      <Text size="sm">
        For a mistake in recording. The {php(Math.abs(f.amount))} and its budget both go back to
        where they were.
      </Text>
      {fields}
    </FormModal>
  );
}
