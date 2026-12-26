// SPDX-License-Identifier: GPL-3.0-or-later
// Expenses from proposal to released cash. Liquidation has its own page.

import {
  Alert,
  Anchor,
  Button,
  Card,
  Grid,
  Group,
  Space,
  Stack,
  Stepper,
  Table,
  Text,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import type { Go } from "../App";
import {
  api,
  type Expense,
  type ExpenseKind,
  type ExpenseRow,
  type Settings,
  type Stage,
} from "../api";
import { php, quantity } from "../money";
import {
  Chip,
  Empty,
  Loaded,
  Money,
  PageTitle,
  Panel,
  showDate,
  type Tone,
  useSettings,
  useSorted,
} from "../ui";
import { ReceiptNo } from "./Acknowledgement";
import { DocumentButtons } from "./Documents";
import { AdditionalForm, ExpenseForm } from "./ExpenseForm";
import { CancelModal, IssueModal, ReleaseModal, SignModal, WithdrawModal } from "./ExpenseSteps";
import { Files } from "./Files";
import { useProjects } from "./Resolutions";

const STAGES: Record<Stage, [string, Tone?]> = {
  proposed: ["Proposed"],
  approved: ["Approved"],
  dv_issued: ["For signature", "warn"],
  dv_signed: ["Signed", "warn"],
  cash_withdrawn: ["Cash ready", "warn"],
  released: ["Released", "good"],
  receipts_in: ["Receipts in", "good"],
  liquidated: ["Liquidated", "good"],
  closed: ["Closed", "good"],
  cancelled: ["Cancelled", "bad"],
};

const ORDER: Stage[] = [
  "proposed",
  "approved",
  "dv_issued",
  "dv_signed",
  "cash_withdrawn",
  "released",
];

const LIQUIDATING: Stage[] = ["receipts_in", "liquidated", "closed"];

export const StageBadge = ({ stage }: { stage: Stage }) => (
  <Chip tone={STAGES[stage][1]}>{STAGES[stage][0]}</Chip>
);

const PLACE = Object.keys(STAGES);

/** What to call an expense that is not released before it is spent. */
export const KIND: Record<ExpenseKind, string | null> = {
  standard: null,
  reimbursement: "Reimbursement",
  supplemental: "Additional payment",
};

export function ExpenseTable({
  list,
  rows,
  go,
  empty,
}: {
  /** Which list this is, to remember its order. */
  list: string;
  rows: ExpenseRow[];
  go: Go;
  empty: string;
}) {
  const order = useSorted(list, {
    project: (x: ExpenseRow) => x.project,
    payee: (x) => x.payee,
    number: (x) => x.dvNumber,
    date: (x) => x.date,
    amount: (x) => x.total,
    stage: (x) => PLACE.indexOf(x.stage),
  });
  return (
    <Table verticalSpacing="sm" highlightOnHover>
      <Table.Thead>
        <Table.Tr>
          {order.head({ project: "Project" })}
          {order.head({ payee: "Payee" })}
          {order.head({ number: "DV No.", date: "Date" })}
          {order.head({ amount: "Amount" }, { ta: "right" })}
          {order.head({ stage: "Stage" })}
        </Table.Tr>
      </Table.Thead>
      <Table.Tbody>
        {rows.length === 0 && <Empty columns={5}>{empty}</Empty>}
        {order.rows(rows).map((x) => (
          <Table.Tr key={x.id}>
            <Table.Td>
              <Anchor component="button" ta="left" size="sm" onClick={() => go("expenses", x.id)}>
                {x.project}
              </Anchor>
              {(x.resolution || KIND[x.kind]) && (
                <Text size="xs" c="dimmed">
                  {[KIND[x.kind], x.resolution && `Resolution No. ${x.resolution}`]
                    .filter(Boolean)
                    .join(", ")}
                </Text>
              )}
            </Table.Td>
            <Table.Td>{x.payee}</Table.Td>
            <Table.Td>
              {x.dvNumber}
              <Text size="xs" c="dimmed">
                {x.dvNumber ? showDate(x.date) : `Added ${showDate(x.date)}`}
              </Text>
            </Table.Td>
            <Table.Td ta="right">
              <Money value={x.total} />
            </Table.Td>
            <Table.Td>
              <StageBadge stage={x.stage} />
            </Table.Td>
          </Table.Tr>
        ))}
      </Table.Tbody>
    </Table>
  );
}

export function Expenses({ go }: { go: Go }) {
  const list = useQuery({ queryKey: ["expenses"], queryFn: api.expenses });
  const projects = useProjects();
  const [adding, setAdding] = useState(false);
  return (
    <>
      <PageTitle title="Expenses">
        <Button disabled={!projects.data?.length} onClick={() => setAdding(true)}>
          New expense
        </Button>
      </PageTitle>
      {projects.data?.length === 0 && (
        <Alert mb="md">
          An expense belongs to a project.{" "}
          <Anchor component="button" size="sm" onClick={() => go("projects")}>
            Add the project first
          </Anchor>
          , with its resolution and budget.
        </Alert>
      )}
      <Loaded query={list}>
        {(rows) => (
          <Panel title="Expenses" note="resolution, DV, release">
            <ExpenseTable list="expenses" rows={rows} go={go} empty="No expenses yet." />
          </Panel>
        )}
      </Loaded>
      {adding && (
        <ExpenseForm
          edit={null}
          onClose={() => setAdding(false)}
          onSaved={(id) => go("expenses", id)}
        />
      )}
    </>
  );
}

export type Step = "edit" | "issue" | "sign" | "withdraw" | "release" | "cancel";

export function ExpensePage({ id, go }: { id: number; go: Go }) {
  const query = useQuery({ queryKey: ["expense", id], queryFn: () => api.expense(id) });
  const settings = useSettings();
  return (
    <>
      <PageTitle title="Expenses" />
      <Anchor component="button" size="sm" onClick={() => go("expenses")}>
        All expenses
      </Anchor>
      <Loaded query={query}>
        {(x) =>
          settings.data ? <ExpenseView expense={x} settings={settings.data} go={go} /> : null
        }
      </Loaded>
    </>
  );
}

function ExpenseView({
  expense: x,
  settings,
  go,
}: {
  expense: Expense;
  settings: Settings;
  go: Go;
}) {
  const [step, setStep] = useState<Step | null>(null);
  const close = () => setStep(null);
  const cancelled = x.stage === "cancelled";
  const liquidating = LIQUIDATING.includes(x.stage);
  // The receipts of a reimbursement are in from the start.
  const undoable = !liquidating || (x.kind === "reimbursement" && x.stage === "receipts_in");
  return (
    <Stack gap="lg" mt="xs">
      <Group justify="space-between" align="flex-start">
        <div>
          <Text component="h2" fz={26} m={0} ff="var(--serif)" fw={400}>
            {x.project}
          </Text>
          <Group gap="xs" mt={4}>
            {KIND[x.kind] && <Chip>{KIND[x.kind]}</Chip>}
            <StageBadge stage={x.stage} />
            <Text size="sm" className="num">
              {x.dvNumber}
            </Text>
          </Group>
        </div>
        <Text fz={28} fw={700}>
          <Money value={x.total} />
        </Text>
      </Group>

      {x.replaces && (
        <Alert color="gray">
          This replaces a cancelled expense.{" "}
          <Anchor
            component="button"
            size="sm"
            onClick={() => go("expenses", x.replaces ?? undefined)}
          >
            See the original
          </Anchor>
        </Alert>
      )}
      {x.parentId && (
        <Alert color="gray">
          This pays what was spent above the release of {x.parentDv}.{" "}
          <Anchor component="button" size="sm" onClick={() => go("liquidation", x.parentId ?? 0)}>
            See its receipts
          </Anchor>
        </Alert>
      )}
      {cancelled ? (
        <Alert color="red" title={`Cancelled ${showDate(x.cancelledOn)}`}>
          <Text size="sm">{x.cancelReason}</Text>
          {x.replacedBy && (
            <Anchor
              component="button"
              size="sm"
              onClick={() => go("expenses", x.replacedBy ?? undefined)}
            >
              See the expense that replaced it
            </Anchor>
          )}
        </Alert>
      ) : (
        <Stepper active={liquidating ? ORDER.length : ORDER.indexOf(x.stage) + 1} size="xs">
          <Stepper.Step label="Proposed" />
          <Stepper.Step label="Approved" description={x.resolution && `Res. No. ${x.resolution}`} />
          <Stepper.Step label="DV issued" description={showDate(x.dvIssuedOn)} />
          <Stepper.Step label="Signed" description={showDate(x.dvSignedOn)} />
          <Stepper.Step
            label="Cash ready"
            description={
              x.releasedOn && !x.withdrawnOn ? "From cash on hand" : showDate(x.withdrawnOn)
            }
          />
          <Stepper.Step label="Released" description={showDate(x.releasedOn)} />
        </Stepper>
      )}

      <Card withBorder>
        <Stack gap="sm" align="flex-start">
          {!cancelled && <NextStep expense={x} open={setStep} go={go} />}
          <Group gap="xs">
            {x.dvDocumentId && x.dvNumber && (
              <DocumentButtons id={x.dvDocumentId} number={x.dvNumber} what="DV" />
            )}
            {x.rerDocumentId && x.rerNumber && (
              <DocumentButtons id={x.rerDocumentId} number={x.rerNumber} what="RER" />
            )}
            {!cancelled && undoable && (
              <Button variant="subtle" color="red" onClick={() => setStep("cancel")}>
                {x.dvNumber ? "Cancel this DV" : "Cancel this expense"}
              </Button>
            )}
          </Group>
        </Stack>
      </Card>

      <Grid>
        <Grid.Col span={7}>
          {x.kind === "reimbursement" ? (
            <PaidReceipts expense={x} />
          ) : (
            <Panel title="Budget">
              <Table>
                <Table.Tbody>
                  {x.lines.map((l, i) => (
                    <Table.Tr key={i}>
                      <Table.Td>
                        {l.particulars}
                        {l.quantityMilli !== null && l.unitCost !== null && (
                          <Text span size="sm" c="dimmed">
                            {" "}
                            ({quantity(l.quantityMilli)} at {php(l.unitCost)})
                          </Text>
                        )}
                      </Table.Td>
                      <Table.Td ta="right">
                        <Money value={l.amount} />
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
                <Table.Tfoot>
                  <Table.Tr>
                    <Table.Th>Total</Table.Th>
                    <Table.Th ta="right">
                      <Money value={x.total} />
                    </Table.Th>
                  </Table.Tr>
                </Table.Tfoot>
              </Table>
            </Panel>
          )}
          <Space h="md" />
          <Panel title="Charged to">
            <Table>
              <Table.Tbody>
                {x.shares.length === 0 && <Empty columns={2}>No fund is chosen yet.</Empty>}
                {x.shares.map((s) => (
                  <Table.Tr key={s.fundId}>
                    <Table.Td>
                      {s.fund}
                      {!x.releasedOn && !cancelled && (
                        <Text size="sm" c={s.balance < s.amount ? "red" : "dimmed"}>
                          Holds {php(s.balance)} now
                        </Text>
                      )}
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={s.amount} />
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Panel>
        </Grid.Col>
        <Grid.Col span={5}>
          <Panel title="Details" pad>
            <Stack gap="xs">
              <Fact label="Payee">
                {x.payeeName}
                {x.payeePosition && `, ${x.payeePosition}`}
              </Fact>
              <Fact label="Purpose">{x.purpose}</Fact>
              {x.resolution && (
                <Fact label="Resolution">
                  No. {x.resolution}: {x.resolutionTitle}
                </Fact>
              )}
              {x.proposalNo && <Fact label="Proposal">{x.proposalNo}</Fact>}
              {x.activityStartsOn && (
                <Fact label="Activity">
                  {showDate(x.activityStartsOn)}
                  {x.activityEndsOn &&
                    x.activityEndsOn !== x.activityStartsOn &&
                    ` to ${showDate(x.activityEndsOn)}`}
                </Fact>
              )}
              {x.withdrawalSlipNo && <Fact label="Withdrawal slip">{x.withdrawalSlipNo}</Fact>}
            </Stack>
          </Panel>
          <Space h="md" />
          <Panel title="Receipts and documents" pad>
            <Files target={{ expense: x.id }} />
          </Panel>
        </Grid.Col>
      </Grid>

      {step === "edit" &&
        (x.parentId ? (
          <AdditionalForm parentId={x.parentId} edit={x} onClose={close} />
        ) : (
          <ExpenseForm edit={x} onClose={close} />
        ))}
      {step === "issue" && <IssueModal expense={x} settings={settings} onClose={close} />}
      {step === "sign" && <SignModal expense={x} onClose={close} />}
      {step === "withdraw" && <WithdrawModal expense={x} settings={settings} onClose={close} />}
      {step === "release" && <ReleaseModal expense={x} settings={settings} onClose={close} />}
      {step === "cancel" && <CancelModal expense={x} settings={settings} go={go} onClose={close} />}
    </Stack>
  );
}

/** What a reimbursement pays back. */
function PaidReceipts({ expense: x }: { expense: Expense }) {
  const fixed = ["liquidated", "closed", "cancelled"].includes(x.stage);
  return (
    <Panel title="Receipts already paid" note={`by ${x.payeeName}`}>
      <Table>
        <Table.Tbody>
          {x.receipts.map((r) => (
            <Table.Tr key={r.id}>
              <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(r.date)}</Table.Td>
              <Table.Td>
                <ReceiptNo line={r} date={r.date} fixed={fixed} />
              </Table.Td>
              <Table.Td>{r.particulars}</Table.Td>
              <Table.Td ta="right">
                <Money value={r.amount} />
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
        <Table.Tfoot>
          <Table.Tr>
            <Table.Th colSpan={3}>Total</Table.Th>
            <Table.Th ta="right">
              <Money value={x.total} />
            </Table.Th>
          </Table.Tr>
        </Table.Tfoot>
      </Table>
    </Panel>
  );
}

function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div>
      <Text size="xs" c="dimmed">
        {label}
      </Text>
      <Text size="sm">{children}</Text>
    </div>
  );
}

export function Notes({ color, title, items }: { color: string; title: string; items: string[] }) {
  return items.length ? (
    <Alert color={color} title={title} w="100%">
      {items.map((t) => (
        <Text size="sm" key={t}>
          {t}
        </Text>
      ))}
    </Alert>
  ) : null;
}

function NextStep({ expense: x, open, go }: { expense: Expense; open: (s: Step) => void; go: Go }) {
  const { blocks, warnings } = x.readiness;
  const signsRer = x.kind !== "standard";
  switch (x.stage) {
    case "proposed":
    case "approved":
      return (
        <>
          <Notes color="orange" title="Before the DV can be issued" items={blocks} />
          <Notes color="yellow" title="Worth checking" items={warnings} />
          {blocks.length === 0 && (
            <Text size="sm">Every fund charged has the cash. The DV can be issued.</Text>
          )}
          <Group gap="xs">
            <Button disabled={blocks.length > 0} onClick={() => open("issue")}>
              Issue the DV
            </Button>
            <Button variant="default" onClick={() => open("edit")}>
              Edit
            </Button>
          </Group>
        </>
      );
    case "dv_issued":
      return (
        <>
          <Text size="sm">Print the DV and have the Treasurer, President and Adviser sign it.</Text>
          <Button onClick={() => open("sign")}>Record the signatures</Button>
        </>
      );
    case "dv_signed":
      return (
        <>
          <Text size="sm">
            Withdraw the amount from the bank, or release it now if Cash on Hand already has it.
            {signsRer && " The payee also signs a Reimbursement Expense Receipt."}
          </Text>
          <Group gap="xs">
            <Button onClick={() => open("withdraw")}>Record the withdrawal</Button>
            <Button variant="default" onClick={() => open("release")}>
              Release from Cash on Hand
            </Button>
          </Group>
        </>
      );
    case "cash_withdrawn":
      return (
        <>
          <Text size="sm">
            The cash is ready. Hand it to {x.payeeName} and have them sign Received By on the DV
            {signsRer && ", and the Reimbursement Expense Receipt that the next step makes"}.
          </Text>
          <Button onClick={() => open("release")}>Record the release</Button>
        </>
      );
    default:
      return (
        <>
          <Text size="sm">
            {x.stage === "closed"
              ? "The liquidation report was adopted and this expense is closed."
              : x.kind === "reimbursement"
                ? `Paid back on ${showDate(x.releasedOn)}. Its liquidation report comes next.`
                : x.parentId
                  ? `Paid on ${showDate(x.releasedOn)}. It is reported with the first release.`
                  : `The cash was released on ${showDate(x.releasedOn)}. Its receipts and liquidation report come next.`}
          </Text>
          <Button onClick={() => go("liquidation", x.parentId ?? x.id)}>
            Open the liquidation
          </Button>
        </>
      );
  }
}
