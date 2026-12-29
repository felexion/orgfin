// SPDX-License-Identifier: GPL-3.0-or-later
// After the release: receipts, the cash that comes back, the report and its
// adoption.

import {
  Alert,
  Anchor,
  Button,
  Card,
  Checkbox,
  Group,
  SegmentedControl,
  Select,
  Stack,
  Stepper,
  Table,
  Text,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useRef, useState } from "react";
import type { Go } from "../App";
import { api, type Liquidation, type LiquidationDetail, type Receipt, type Settings } from "../api";
import { lineAmount, parseQuantity, php, quantity, sum } from "../money";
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
  ParsedField,
  Problem,
  Stats,
  showDate,
  TextField,
  type Tone,
  today,
  useAction,
  useSettings,
  useSorted,
} from "../ui";
import { ReceiptNo } from "./Acknowledgement";
import { DocumentButtons } from "./Documents";
import { AdditionalForm } from "./ExpenseForm";
import { useSigners } from "./ExpenseSteps";
import { Files } from "./Files";
import { treasurer } from "./Journal";

export function useLiquidations() {
  const day = today();
  return useQuery({ queryKey: ["liquidations", day], queryFn: () => api.liquidations(day) });
}

function State({ row: l }: { row: Liquidation }) {
  const [label, tone]: [string, Tone?] = l.overdue
    ? [l.stage === "released" ? "Receipts overdue" : "Report overdue", "bad"]
    : l.stage === "released"
      ? ["Receipts due", "warn"]
      : l.stage === "receipts_in"
        ? ["Report due", "warn"]
        : l.stage === "liquidated"
          ? ["For adoption", "warn"]
          : ["Closed", "good"];
  return <Chip tone={tone}>{label}</Chip>;
}

const isOpen = (l: Liquidation) => l.stage !== "closed";

const PLACE: Liquidation["stage"][] = ["released", "receipts_in", "liquidated", "closed"];

/** The date shown under "Next". */
const nextDate = (l: Liquidation) =>
  l.stage === "released"
    ? l.receiptsDue
    : l.stage === "receipts_in"
      ? l.reportDue
      : l.stage === "closed"
        ? l.closedOn
        : l.lrIssuedOn;

export function Liquidations({ go }: { go: Go }) {
  const list = useLiquidations();
  const [show, setShow] = useState("open");
  const order = useSorted("liquidation", {
    project: (l: Liquidation) => l.project,
    payee: (l) => l.payee,
    number: (l) => l.dvNumber,
    date: (l) => l.releasedOn,
    released: (l) => l.released,
    spent: (l) => l.spent,
    status: (l) => PLACE.indexOf(l.stage),
    due: nextDate,
  });
  return (
    <>
      <PageTitle title="Liquidation Reports" />
      <Loaded query={list}>
        {(all) => {
          const rows = order.rows(
            all.filter((l) => show === "all" || isOpen(l) === (show === "open")),
          );
          return (
            <Stack gap="sm" align="stretch">
              <SegmentedControl
                style={{ alignSelf: "flex-start" }}
                aria-label="Which to show"
                data={[
                  { value: "open", label: `To finish (${all.filter(isOpen).length})` },
                  { value: "closed", label: "Closed" },
                  { value: "all", label: "All" },
                ]}
                value={show}
                onChange={setShow}
              />
              <Panel title="Released expenses">
                <Table verticalSpacing="sm" highlightOnHover>
                  <Table.Thead>
                    <Table.Tr>
                      {order.head({ project: "Project", payee: "Payee" })}
                      {order.head({ number: "DV and report" })}
                      {order.head({ released: "Released", date: "Date" }, { ta: "right" })}
                      {order.head({ spent: "Receipts" }, { ta: "right" })}
                      {order.head({ status: "Status", due: "Due date" })}
                    </Table.Tr>
                  </Table.Thead>
                  <Table.Tbody>
                    {rows.length === 0 && (
                      <Empty columns={5}>
                        {all.length
                          ? "Nothing here."
                          : "No cash has been released yet. An expense appears here after its release."}
                      </Empty>
                    )}
                    {rows.map((l) => (
                      <Table.Tr key={l.expenseId}>
                        <Table.Td>
                          <Anchor
                            component="button"
                            size="sm"
                            ta="left"
                            onClick={() => go("liquidation", l.expenseId)}
                          >
                            {l.project}
                          </Anchor>
                          <Text size="xs" c="dimmed">
                            {l.payee}
                          </Text>
                        </Table.Td>
                        <Table.Td>
                          {l.dvNumber}
                          {l.lrNumber && (
                            <Text size="xs" c="dimmed">
                              {l.lrNumber}
                            </Text>
                          )}
                        </Table.Td>
                        <Table.Td ta="right">
                          <Money value={l.released} />
                          <Text size="xs" c="dimmed">
                            {showDate(l.releasedOn)}
                          </Text>
                        </Table.Td>
                        <Table.Td ta="right">
                          <Money value={l.spent} />
                        </Table.Td>
                        <Table.Td>
                          <State row={l} />
                          <Text size="xs" c="dimmed">
                            {l.stage === "liquidated" && "Issued "}
                            {showDate(nextDate(l))}
                          </Text>
                        </Table.Td>
                      </Table.Tr>
                    ))}
                  </Table.Tbody>
                </Table>
              </Panel>
            </Stack>
          );
        }}
      </Loaded>
    </>
  );
}

export function LiquidationPage({ id, go }: { id: number; go: Go }) {
  const day = today();
  const query = useQuery({
    queryKey: ["liquidation", id, day],
    queryFn: () => api.liquidation(id, day),
  });
  const settings = useSettings();
  return (
    <>
      <PageTitle title="Liquidation Reports" />
      <Anchor component="button" size="sm" onClick={() => go("liquidation")}>
        All liquidations
      </Anchor>
      <Loaded query={query}>
        {(l) => (settings.data ? <Detail row={l} settings={settings.data} go={go} /> : null)}
      </Loaded>
    </>
  );
}

const STEPS: Liquidation["stage"][] = ["released", "receipts_in", "liquidated", "closed"];

type Dialog = "more" | "finish" | "report" | "adopt" | "reopen" | null;

function Detail({ row: l, settings, go }: { row: LiquidationDetail; settings: Settings; go: Go }) {
  const [dialog, setDialog] = useState<Dialog>(null);
  const close = () => setDialog(null);
  const left = l.released - l.spent;
  const reimbursed = l.kind === "reimbursement";
  const waiting = l.additional.find((a) => !a.releasedOn);
  const flagged = l.receipts.filter((r) => r.flags.length).length;
  const short = left > 0 && l.additional.some((a) => a.releasedOn);
  const difference: [string, string] =
    left < 0
      ? ["Over the release", php(-left)]
      : [l.stage === "released" ? "Should come back" : "Came back", php(left)];
  return (
    <Stack gap="lg" mt="xs">
      <div>
        <Text component="h2" fz={26} m={0} ff="var(--serif)" fw={400}>
          {l.project}
        </Text>
        <Group gap="xs" mt={4}>
          <State row={l} />
          <Text size="sm">{l.payee}</Text>
          <Anchor component="button" size="sm" onClick={() => go("expenses", l.expenseId)}>
            {l.dvNumber}
          </Anchor>
        </Group>
      </div>
      <Stepper active={STEPS.indexOf(l.stage) + 1} size="xs">
        <Stepper.Step
          label={reimbursed ? "Paid back" : "Cash released"}
          description={showDate(l.releasedOn)}
        />
        <Stepper.Step
          label="Receipts complete"
          description={
            l.receiptsCompleteOn ? showDate(l.receiptsCompleteOn) : `Due ${showDate(l.receiptsDue)}`
          }
        />
        <Stepper.Step
          label="Report issued"
          description={l.lrIssuedOn ? showDate(l.lrIssuedOn) : `Due ${showDate(l.reportDue)}`}
        />
        <Stepper.Step label="Adopted and closed" description={showDate(l.adoptedOn)} />
      </Stepper>
      <Stats
        items={[
          [reimbursed ? "Paid back" : "Released", php(l.released)],
          ["Spent, by the receipts", php(l.spent)],
          ...(reimbursed ? [] : [difference]),
        ]}
      />
      <Card withBorder>
        <Stack gap="sm" align="flex-start">
          {l.stage === "released" && (
            <>
              <Text size="sm">
                Enter each receipt below. When all are in, mark them complete. Unspent cash then
                goes back to Cash on Hand and to its funds.
              </Text>
              {left < 0 && (
                <Alert color="yellow" w="100%">
                  <Stack gap="xs" align="flex-start">
                    <Text size="sm">
                      The receipts are {php(-left)} more than what was released.{" "}
                      {waiting
                        ? `An additional payment of ${php(waiting.amount)} is being prepared. Release it before you mark the receipts complete.`
                        : `To pay ${l.payee} for it, the excess needs a new resolution and its own DV. If the organization won't pay it, leave it out of the receipts.`}
                    </Text>
                    {waiting ? (
                      <Button size="xs" onClick={() => go("expenses", waiting.expenseId)}>
                        Open the additional payment
                      </Button>
                    ) : (
                      <Button size="xs" onClick={() => setDialog("more")}>
                        Prepare the additional payment
                      </Button>
                    )}
                  </Stack>
                </Alert>
              )}
              {short && (
                <Alert color="red" w="100%">
                  An additional payment was made, but the receipts are now {php(left)} less than
                  what was paid. Correct them, or cancel the additional payment.
                </Alert>
              )}
              {left >= 0 && waiting && (
                <Alert color="red" w="100%">
                  An additional payment is being prepared, but the receipts are not above the
                  release any more. Cancel it on its own page.
                </Alert>
              )}
              {flagged > 0 && (
                <Alert color="yellow" w="100%">
                  {flagged === 1 ? "One receipt is" : `${flagged} receipts are`} worth checking. See
                  the notes below. You can still go on.
                </Alert>
              )}
              <Button
                disabled={l.receipts.length === 0 || left < 0 || short || waiting !== undefined}
                onClick={() => setDialog("finish")}
              >
                The receipts are complete
              </Button>
            </>
          )}
          {l.stage === "receipts_in" && (
            <>
              <Text size="sm">
                Have the Auditor check the original receipts, then issue the report.
              </Text>
              <Button onClick={() => setDialog("report")}>Issue the report</Button>
            </>
          )}
          {l.stage === "liquidated" && (
            <>
              <Text size="sm">
                Print the report and have it signed. Once a meeting adopts it, record the date to
                close the expense.
              </Text>
              <Button onClick={() => setDialog("adopt")}>Record the adoption</Button>
            </>
          )}
          {l.stage === "closed" && (
            <Text size="sm">Adopted on {showDate(l.adoptedOn)}. This expense is closed.</Text>
          )}
          {l.lrDocumentId && l.lrNumber && (
            <div>
              <Text size="xs" c="dimmed" mb={4}>
                Liquidation Report {l.lrNumber}
              </Text>
              <DocumentButtons id={l.lrDocumentId} number={l.lrNumber} what="report" />
            </div>
          )}
          {l.rerDocumentId && l.rerNumber && (
            <div>
              <Text size="xs" c="dimmed" mb={4}>
                Reimbursement Expense Receipt {l.rerNumber}
              </Text>
              <DocumentButtons id={l.rerDocumentId} number={l.rerNumber} what="RER" />
            </div>
          )}
          {l.crrDocumentId && l.crrNumber && (
            <div>
              <Text size="xs" c="dimmed" mb={4}>
                Cash Return Receipt {l.crrNumber}
              </Text>
              <DocumentButtons id={l.crrDocumentId} number={l.crrNumber} what="cash receipt" />
            </div>
          )}
          {(l.stage === "liquidated" || (l.stage === "receipts_in" && !reimbursed)) && (
            <Button variant="subtle" color="red" onClick={() => setDialog("reopen")}>
              {reimbursed ? "Take the report back" : "Open the receipts again"}
            </Button>
          )}
        </Stack>
      </Card>
      <Receipts row={l} />
      {!reimbursed && <Budget row={l} />}
      {l.additional.length > 0 && <Additional row={l} go={go} />}
      <div className="grid2">
        <Panel title="Funds">
          <Table>
            <Table.Thead>
              <Table.Tr>
                <Table.Th>Fund</Table.Th>
                <Table.Th ta="right">Released</Table.Th>
                <Table.Th ta="right">
                  {l.stage === "released" ? "Will get back" : "Got back"}
                </Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {l.funds.map((f) => (
                <Table.Tr key={f.fund}>
                  <Table.Td>{f.fund}</Table.Td>
                  <Table.Td ta="right">
                    <Money value={f.released} />
                  </Table.Td>
                  <Table.Td ta="right">
                    <Money value={f.returned} />
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Panel>
        <Panel title="Scans and photos" pad>
          <Files target={{ expense: l.expenseId }} />
        </Panel>
      </div>
      {dialog === "more" && (
        <AdditionalForm
          parentId={l.expenseId}
          edit={null}
          onClose={close}
          onSaved={(id) => go("expenses", id)}
        />
      )}
      {dialog === "finish" && <FinishModal row={l} settings={settings} onClose={close} />}
      {dialog === "report" && <ReportModal row={l} settings={settings} onClose={close} />}
      {dialog === "adopt" && <AdoptModal row={l} onClose={close} />}
      {dialog === "reopen" && <ReopenModal row={l} settings={settings} onClose={close} />}
    </Stack>
  );
}

/** The payments for what was spent above the release. */
function Additional({ row: l, go }: { row: LiquidationDetail; go: Go }) {
  return (
    <Panel title="Additional payments" note="for spending above the release">
      <Table>
        <Table.Tbody>
          {l.additional.map((a) => (
            <Table.Tr key={a.expenseId}>
              <Table.Td>
                <Anchor component="button" size="sm" onClick={() => go("expenses", a.expenseId)}>
                  {a.dvNumber ?? "Not issued yet"}
                </Anchor>
                <Text size="xs" c="dimmed">
                  {a.releasedOn ? `Paid ${showDate(a.releasedOn)}` : "Being prepared"}
                </Text>
              </Table.Td>
              <Table.Td>
                {a.rerDocumentId && a.rerNumber && (
                  <Group gap="xs">
                    {a.rerNumber}
                    <DocumentButtons small id={a.rerDocumentId} number={a.rerNumber} what="RER" />
                  </Group>
                )}
              </Table.Td>
              <Table.Td ta="right">
                <Money value={a.amount} />
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
    </Panel>
  );
}

/** The items of each receipt together, in the order they came. */
export function byPaper(items: Receipt[]): Receipt[][] {
  const papers = new Map<number, Receipt[]>();
  for (const r of items) papers.set(r.paper, [...(papers.get(r.paper) ?? []), r]);
  return [...papers.values()];
}

function Receipts({ row: l }: { row: LiquidationDetail }) {
  const [editing, setEditing] = useState<Receipt[] | null>(null);
  const [removing, setRemoving] = useState<number | null>(null);
  const { busy, error, run } = useAction();
  const open = l.stage === "released";
  const lines = new Map(l.budget.map((b) => [b.lineId, b.particulars]));
  const budgeted = l.kind !== "reimbursement";
  return (
    <Panel
      title="Receipts"
      note={
        l.activityStartsOn
          ? `activity ${showDate(l.activityStartsOn)}${l.activityEndsOn && l.activityEndsOn !== l.activityStartsOn ? ` to ${showDate(l.activityEndsOn)}` : ""}`
          : undefined
      }
    >
      <Table>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Date</Table.Th>
            <Table.Th>Receipt no.</Table.Th>
            <Table.Th>What was bought</Table.Th>
            {budgeted && <Table.Th>Budget line</Table.Th>}
            <Table.Th ta="right">Amount</Table.Th>
            {open && <Table.Th />}
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {l.receipts.length === 0 && (
            <Empty columns={4 + Number(budgeted) + Number(open)}>No receipt is entered yet.</Empty>
          )}
          {byPaper(l.receipts).map((paper) =>
            paper.map((r, i) => (
              <Table.Tr key={r.id} className={i ? "same-receipt" : undefined}>
                {i === 0 && (
                  <>
                    <Table.Td rowSpan={paper.length} style={{ whiteSpace: "nowrap" }}>
                      {showDate(r.date)}
                    </Table.Td>
                    <Table.Td rowSpan={paper.length}>
                      <ReceiptNo
                        line={{
                          ...r,
                          particulars: paper.map((p) => p.particulars).join("; "),
                          amount: sum(paper.map((p) => p.amount)),
                        }}
                        date={r.date}
                        fixed={l.stage === "liquidated" || l.stage === "closed"}
                      />
                      {paper.length > 1 && (
                        <Text size="xs" c="dimmed">
                          Total {php(sum(paper.map((p) => p.amount)))}
                        </Text>
                      )}
                      {r.ownMoney && (
                        <Text size="xs" c="dimmed">
                          Paid with own money
                        </Text>
                      )}
                    </Table.Td>
                  </>
                )}
                <Table.Td>
                  {r.particulars}
                  {r.quantityMilli !== null && r.unitCost !== null && (
                    <Text span size="sm" c="dimmed">
                      {" "}
                      ({quantity(r.quantityMilli)} at {php(r.unitCost)})
                    </Text>
                  )}
                  {r.flags.map((f) => (
                    <Text size="xs" c="var(--warn)" key={f}>
                      {f}
                    </Text>
                  ))}
                </Table.Td>
                {budgeted && (
                  <Table.Td>
                    {(r.lineId !== null && lines.get(r.lineId)) || (
                      <Text size="sm" c="dimmed">
                        Not in the budget
                      </Text>
                    )}
                  </Table.Td>
                )}
                <Table.Td ta="right">
                  <Money value={r.amount} />
                </Table.Td>
                {open && i === 0 && (
                  <Table.Td rowSpan={paper.length} ta="right" style={{ whiteSpace: "nowrap" }}>
                    <Button
                      size="compact-xs"
                      variant="subtle"
                      disabled={busy}
                      aria-label={`Edit the receipt for ${r.particulars}`}
                      onClick={() => setEditing(paper)}
                    >
                      Edit
                    </Button>
                    {!r.arNumber && (
                      <Button
                        size="compact-xs"
                        variant="subtle"
                        color={removing === r.id ? "red" : "gray"}
                        disabled={busy}
                        aria-label={`Remove the receipt for ${r.particulars}`}
                        onClick={() => {
                          if (removing !== r.id) return setRemoving(r.id);
                          if (editing?.[0]?.paper === r.paper) setEditing(null);
                          run(() => api.deleteReceipt(l.expenseId, r.id)).then(() =>
                            setRemoving(null),
                          );
                        }}
                      >
                        {removing === r.id ? "Remove it?" : "Remove"}
                      </Button>
                    )}
                  </Table.Td>
                )}
              </Table.Tr>
            )),
          )}
        </Table.Tbody>
        <Table.Tfoot>
          <Table.Tr>
            <Table.Th colSpan={3 + Number(budgeted)}>Total</Table.Th>
            <Table.Th ta="right">
              <Money value={l.spent} />
            </Table.Th>
            {open && <Table.Th />}
          </Table.Tr>
        </Table.Tfoot>
      </Table>
      <Problem text={error} />
      {open && (
        <ReceiptForm
          key={editing?.[0]?.id ?? "new"}
          row={l}
          edit={editing}
          onDone={() => setEditing(null)}
        />
      )}
    </Panel>
  );
}

interface Item {
  key: number;
  id: number | null;
  line: string | null;
  particulars: string;
  quantity: number | null;
  unitCost: number | null;
  amount: number | null;
}

const NOT_BUDGETED = "none";

/** Stays in place after each receipt, ready for the next one in the pile. */
function ReceiptForm({
  row: l,
  edit,
  onDone,
}: {
  row: LiquidationDetail;
  edit: Receipt[] | null;
  onDone: () => void;
}) {
  const blank = (line: string | null = null): Item => ({
    key: nextKey(),
    id: null,
    line,
    particulars: "",
    quantity: null,
    unitCost: null,
    amount: null,
  });
  const head = edit?.[0];
  const [date, setDate] = useState(
    head?.date ?? l.receipts.at(-1)?.date ?? l.activityStartsOn ?? l.releasedOn,
  );
  const [reference, setReference] = useState(head?.reference ?? "");
  const [ownMoney, setOwnMoney] = useState(head?.ownMoney ?? false);
  const [items, setItems] = useState<Item[]>(
    () =>
      edit?.map((r) => ({
        key: nextKey(),
        id: r.id,
        line: r.lineId === null ? NOT_BUDGETED : String(r.lineId),
        particulars: r.particulars,
        quantity: r.quantityMilli,
        unitCost: r.unitCost,
        amount: r.amount,
      })) ?? [blank()],
  );
  const first = useRef<HTMLInputElement>(null);
  const { busy, error, run } = useAction();
  // The vendor signed for these, so only the budget lines can change.
  const signed = Boolean(head?.arNumber);
  const change = (key: number, part: Partial<Item>) =>
    setItems((o) =>
      o.map((i) => {
        if (i.key !== key) return i;
        const next = { ...i, ...part };
        // Filled in from the quantity and cost, and still free to change.
        if (
          ("quantity" in part || "unitCost" in part) &&
          next.quantity !== null &&
          next.unitCost !== null
        )
          next.amount = lineAmount(next.quantity, next.unitCost);
        return next;
      }),
    );
  return (
    <form
      style={{ borderTop: "1px solid var(--line)", padding: 18 }}
      onSubmit={async (e) => {
        e.preventDefault();
        if (busy) return;
        const ok = await run(async () => {
          await api.saveReceipt({
            id: head?.id ?? null,
            expenseId: l.expenseId,
            date,
            reference,
            ownMoney,
            items: items.map((i) => {
              if (!i.amount) throw new Error("Enter the amount of every item.");
              return {
                id: i.id,
                lineId: i.line && i.line !== NOT_BUDGETED ? Number(i.line) : null,
                particulars: i.particulars,
                quantityMilli: i.quantity,
                unitCost: i.unitCost,
                amount: i.amount,
              };
            }),
          });
        });
        if (!ok) return;
        if (edit) return onDone();
        setReference("");
        setOwnMoney(false);
        setItems([blank()]);
        first.current?.focus();
      }}
    >
      <Stack gap="sm">
        <Text size="sm" fw={600}>
          {edit ? "Correct this receipt" : "Add a receipt"}
        </Text>
        <Group align="flex-end">
          <DateField
            label="Date"
            required
            w={160}
            disabled={signed}
            value={date}
            onChange={setDate}
          />
          <TextField
            ref={first}
            label="Receipt no."
            w={170}
            placeholder={signed ? "Has an AR" : undefined}
            disabled={signed}
            value={reference}
            onChange={setReference}
          />
          <Checkbox
            pb={8}
            label="Paid with someone's own money, to be paid back from the released cash"
            checked={ownMoney}
            onChange={(e) => setOwnMoney(e.currentTarget.checked)}
          />
        </Group>
        <Table verticalSpacing={4} withRowBorders={false}>
          <Table.Thead>
            <Table.Tr>
              <Table.Th w={190}>Budget line</Table.Th>
              <Table.Th>What was bought</Table.Th>
              <Table.Th w={90} ta="right">
                Quantity
              </Table.Th>
              <Table.Th w={120} ta="right">
                Unit cost
              </Table.Th>
              <Table.Th w={130} ta="right">
                Amount
              </Table.Th>
              <Table.Th w={90} />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {items.map((i, n) => (
              <Table.Tr key={i.key}>
                <Table.Td>
                  <Select
                    aria-label={`Budget line ${n + 1}`}
                    placeholder="Choose"
                    required
                    allowDeselect={false}
                    data={[
                      ...l.budget.map((b) => ({ value: String(b.lineId), label: b.particulars })),
                      { value: NOT_BUDGETED, label: "Not in the budget" },
                    ]}
                    value={i.line}
                    onChange={(line) => change(i.key, { line })}
                  />
                </Table.Td>
                <Table.Td>
                  <TextField
                    aria-label={`What was bought ${n + 1}`}
                    required
                    disabled={signed}
                    value={i.particulars}
                    onChange={(particulars) => change(i.key, { particulars })}
                  />
                </Table.Td>
                <Table.Td>
                  <ParsedField
                    aria-label={`Quantity ${n + 1}`}
                    disabled={signed}
                    value={i.quantity}
                    onChange={(q) => change(i.key, { quantity: q })}
                    parse={parseQuantity}
                    format={quantity}
                    problem="Type a number, such as 10 or 1.5"
                  />
                </Table.Td>
                <Table.Td>
                  <MoneyField
                    aria-label={`Unit cost ${n + 1}`}
                    disabled={signed}
                    value={i.unitCost}
                    onChange={(unitCost) => change(i.key, { unitCost })}
                  />
                </Table.Td>
                <Table.Td>
                  <MoneyField
                    aria-label={`Amount ${n + 1}`}
                    required
                    disabled={signed}
                    value={i.amount}
                    onChange={(amount) => change(i.key, { amount })}
                  />
                </Table.Td>
                <Table.Td>
                  <Button
                    variant="subtle"
                    color="gray"
                    size="compact-sm"
                    disabled={items.length === 1 || signed}
                    aria-label={`Remove item ${n + 1}`}
                    onClick={() => setItems((o) => o.filter((x) => x.key !== i.key))}
                  >
                    Remove
                  </Button>
                </Table.Td>
              </Table.Tr>
            ))}
            <Table.Tr>
              <Table.Td colSpan={3}>
                <Button
                  variant="light"
                  size="xs"
                  disabled={signed}
                  onClick={() => setItems((o) => [...o, blank(o.at(-1)?.line)])}
                >
                  Add an item
                </Button>
              </Table.Td>
              <Table.Th ta="right">Receipt total</Table.Th>
              <Table.Th ta="right" pr="lg">
                <Money value={sum(items.map((i) => i.amount))} />
              </Table.Th>
              <Table.Td />
            </Table.Tr>
          </Table.Tbody>
        </Table>
        <Group>
          <Button type="submit" loading={busy}>
            {edit ? "Save" : "Add the receipt"}
          </Button>
          {edit && (
            <Button variant="default" onClick={onDone}>
              Cancel
            </Button>
          )}
        </Group>
        <Problem text={error} />
      </Stack>
    </form>
  );
}

/** What each line of the DV was planned to cost, and what it did. */
function Budget({ row: l }: { row: LiquidationDetail }) {
  const other = l.spent - sum(l.budget.map((b) => b.spent));
  const rows = [
    ...l.budget,
    ...(other ? [{ lineId: 0, particulars: "Not in the budget", budget: 0, spent: other }] : []),
  ];
  return (
    <Panel title="Budget and spending" note="by the lines of the DV">
      <Table>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Budget line</Table.Th>
            <Table.Th ta="right">Budget</Table.Th>
            <Table.Th ta="right">Spent</Table.Th>
            <Table.Th ta="right">Left</Table.Th>
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.map((b) => (
            <Table.Tr key={b.lineId}>
              <Table.Td>{b.particulars}</Table.Td>
              <Table.Td ta="right">
                <Money value={b.budget} />
              </Table.Td>
              <Table.Td ta="right">
                <Money value={b.spent} />
              </Table.Td>
              <Table.Td ta="right">
                <Money value={b.budget - b.spent} />
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
    </Panel>
  );
}

interface StepProps {
  row: LiquidationDetail;
  onClose: () => void;
}

function FinishModal({ row: l, settings, onClose }: StepProps & { settings: Settings }) {
  const [date, setDate] = useState(later(today(), l.releasedOn));
  const { fields, people } = useSigners(settings, ["treasurer"]);
  const back = l.released - l.spent;
  const own = sum(l.receipts.filter((r) => r.ownMoney).map((r) => r.amount));
  const [paidBackTo, setPaidBackTo] = useState(l.payee);
  return (
    <FormModal
      title="The receipts are complete"
      submit={back ? `Receive ${php(back)}` : "Mark them complete"}
      onClose={onClose}
      onSubmit={async () => {
        const crr = await api.finishReceipts(l.expenseId, date, people, own ? paidBackTo : null);
        done(crr ? `${crr.number} issued.` : "Receipts complete.");
      }}
    >
      {back ? (
        <Text size="sm">
          {l.payee} spent {php(l.spent)} and gives back {php(back)}. Count it before you record it.
          It goes into Cash on Hand, and OrgFin issues a Cash Return Receipt.
        </Text>
      ) : (
        <Text size="sm">
          All {php(l.released)} was spent, so no cash comes back. The receipts are locked after
          this.
        </Text>
      )}
      {own > 0 && (
        <>
          <Text size="sm">
            {php(own)} was paid with someone's own money and paid back from the released cash.
            OrgFin issues a Reimbursement Expense Receipt for them to sign.
          </Text>
          <TextField label="Paid back to" required value={paidBackTo} onChange={setPaidBackTo} />
        </>
      )}
      {(back > 0 || own > 0) && fields}
      <DateField label="Date" required value={date} onChange={setDate} />
    </FormModal>
  );
}

function ReportModal({ row: l, settings, onClose }: StepProps & { settings: Settings }) {
  const [date, setDate] = useState(later(today(), l.receiptsCompleteOn ?? ""));
  const { fields, people } = useSigners(settings, ["auditor", "president", "adviser"]);
  return (
    <FormModal
      title="Issue the liquidation report"
      submit="Issue the report"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        const lr = await api.issueReport(l.expenseId, date, people);
        done(`${lr.number} issued.`);
      }}
    >
      <Text size="sm">
        The report gets the next number. {l.payee} also signs it, to certify that it is correct.
      </Text>
      <DateField label="Report date" required w={200} value={date} onChange={setDate} />
      {fields}
    </FormModal>
  );
}

function AdoptModal({ row: l, onClose }: StepProps) {
  const [date, setDate] = useState(today());
  return (
    <FormModal
      title="Record the adoption"
      submit="Adopt and close"
      onClose={onClose}
      onSubmit={async () => {
        await api.adoptReport(l.expenseId, date, later(today(), date));
        done("The expense is closed.");
      }}
    >
      <Text size="sm">
        Enter the date of the meeting that adopted {l.lrNumber}. This closes the expense, and it
        can't be opened again.
      </Text>
      <DateField label="Date of the meeting" required value={date} onChange={setDate} />
    </FormModal>
  );
}

function ReopenModal({ row: l, settings, onClose }: StepProps & { settings: Settings }) {
  const [date, setDate] = useState(today());
  const [reason, setReason] = useState("");
  const [by, setBy] = useState(treasurer(settings));
  const reimbursed = l.kind === "reimbursement";
  const papers = [l.lrNumber, l.crrNumber, reimbursed ? null : l.rerNumber]
    .filter(Boolean)
    .join(", ");
  return (
    <FormModal
      title={reimbursed ? "Take the report back" : "Open the receipts again"}
      submit={reimbursed ? "Take it back" : "Open them again"}
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.reopenReceipts(l.expenseId, date, reason, by);
        done(reimbursed ? "The report was taken back." : "The receipts can be changed again.");
      }}
    >
      <Text size="sm">
        To fix a mistake before the report is adopted.
        {papers && ` ${papers} will be void, and the numbers stay used.`}
        {l.crrNumber &&
          ` The ${php(l.released - l.spent)} that came back is taken out of Cash on Hand until you record it again.`}
      </Text>
      <TextField label="Reason" required data-autofocus value={reason} onChange={setReason} />
      <DateField label="Date" required value={date} onChange={setDate} />
      <TextField label="Recorded by" required value={by} onChange={setBy} />
    </FormModal>
  );
}
