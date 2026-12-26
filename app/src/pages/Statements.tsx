// SPDX-License-Identifier: GPL-3.0-or-later
// The Statement of Cash Flows and the movement of each fund, for any days.

import {
  Alert,
  Anchor,
  Autocomplete,
  Button,
  Group,
  SegmentedControl,
  Select,
  Stack,
  Table,
  Text,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import type { Go } from "../App";
import {
  api,
  type CashFlow,
  type FundMovement,
  type InCharge,
  type Period,
  type StatementKind,
  type StatementRow,
} from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  Empty,
  Loaded,
  Money,
  PageTitle,
  Panel,
  Stats,
  showDate,
  today,
} from "../ui";
import { DocumentButtons } from "./Documents";
import { StageBadge } from "./Expenses";
import { PaperModal } from "./Papers";
import { BudgetTable } from "./Projects";

const NAMES: Record<StatementKind, string> = {
  SCF: "Statement of Cash Flows",
  FM: "Fund Movement Report",
  MR: "Treasurer's Report",
};
const SIGNERS: (keyof InCharge)[] = ["treasurer", "auditor", "president", "adviser"];
const OTHER = "other";
const MEETINGS = ["Regular meeting", "General Assembly"];

/** `kind` is one of the statements, or "MR:" and the name of a meeting. */
export function Statements({ kind: first, go }: { kind: string | undefined; go: Go }) {
  const day = today();
  const list = useQuery({ queryKey: ["statements", day], queryFn: () => api.statements(day) });
  const since = useQuery({
    queryKey: ["meeting-period", day],
    queryFn: () => api.meetingPeriod(day),
  });
  const [kind, setKind] = useState<StatementKind>(
    first === "FM" ? "FM" : first?.startsWith("MR") ? "MR" : "SCF",
  );
  const [meeting, setMeeting] = useState(first?.slice(3) || (MEETINGS[0] ?? ""));
  const reports = kind === "MR";
  const [chosen, setChosen] = useState<string | null>(null);
  const [days, setDays] = useState<Period | null>(null);
  const [making, setMaking] = useState(false);
  const presets = [...(reports && since.data ? [since.data] : []), ...(list.data?.periods ?? [])];
  const period = days ?? presets[0] ?? null;
  const { from, to } = period ?? { from: "", to: "" };
  const query = useQuery({
    queryKey: ["statement", from, to],
    queryFn: () => api.statement(from, to),
    enabled: from !== "" && to !== "",
    placeholderData: (old) => old,
  });
  const again = list.data?.issued.find(
    (i) =>
      i.kind === kind &&
      i.from === from &&
      i.to === to &&
      !i.voided &&
      (!reports || i.meeting === meeting.trim()),
  );
  return (
    <>
      <PageTitle
        title="Statements"
        prints={
          <Button disabled={!query.data || query.isError} onClick={() => setMaking(true)}>
            Make the {kind === "SCF" ? "statement" : "report"}
          </Button>
        }
      />
      <Loaded query={list}>
        {({ issued }) => (
          <Stack gap="md">
            <Group align="flex-end">
              <SegmentedControl
                aria-label="Which statement"
                data={[
                  { value: "SCF", label: "Cash flows" },
                  { value: "FM", label: "Each fund" },
                  { value: "MR", label: "For a meeting" },
                ]}
                value={kind}
                onChange={(v) => {
                  setKind(v as StatementKind);
                  // A report for a meeting starts from the last one.
                  if (reports || v === "MR") {
                    setChosen(null);
                    setDays(null);
                  }
                }}
              />
              <Select
                label="Period"
                w={190}
                allowDeselect={false}
                data={[
                  ...presets.map((p) => ({ value: p.label, label: p.label })),
                  { value: OTHER, label: "Other days" },
                ]}
                value={chosen ?? presets[0]?.label ?? null}
                onChange={(v) => {
                  setChosen(v);
                  const preset = presets.find((p) => p.label === v);
                  if (preset) setDays(preset);
                }}
              />
              {(["from", "to"] as const).map((end) => (
                <DateField
                  key={end}
                  label={end === "from" ? "From" : "To"}
                  value={period?.[end] ?? ""}
                  onChange={(v) => {
                    setChosen(OTHER);
                    setDays({ label: OTHER, from, to, [end]: v });
                  }}
                />
              ))}
            </Group>
            {reports && from && to && <Meeting from={from} to={to} go={go} />}
            <Loaded query={query}>
              {(s) =>
                reports ? null : kind === "SCF" ? (
                  <Cash cash={s.cash} from={s.from} to={s.to} go={go} />
                ) : (
                  <FundTable funds={s.funds} from={s.from} to={s.to} />
                )
              }
            </Loaded>
            <Panel title="Made this semester">
              <Table verticalSpacing="sm">
                <Table.Tbody>
                  {issued.length === 0 && <Empty columns={3}>No statement is made yet.</Empty>}
                  {issued.map((i) => (
                    <Table.Tr key={i.documentId}>
                      <Table.Td>
                        <span className="num">{i.number}</span>{" "}
                        {i.voided && <Chip tone="bad">Replaced</Chip>}
                        <Text size="xs" c="dimmed">
                          {[NAMES[i.kind], i.meeting, `made ${showDate(i.date)}`]
                            .filter(Boolean)
                            .join(", ")}
                        </Text>
                      </Table.Td>
                      <Table.Td>
                        {showDate(i.from)} to {showDate(i.to)}
                      </Table.Td>
                      <Table.Td>
                        <DocumentButtons
                          small
                          id={i.documentId}
                          number={i.number}
                          what="statement"
                        />
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Panel>
          </Stack>
        )}
      </Loaded>
      {making && period && (
        <PaperModal
          title={NAMES[kind]}
          submit={kind === "SCF" ? "Make the statement" : "Make the report"}
          what={kind === "SCF" ? "statement" : "report"}
          roles={SIGNERS}
          from={to}
          issue={(date, people) =>
            reports
              ? api.issueMeetingReport(meeting, from, to, date, day, people)
              : api.issueStatement(kind, from, to, date, people)
          }
          onClose={() => setMaking(false)}
        >
          <Text size="sm">
            For {showDate(from)} to {showDate(to)}. It takes the next number and keeps the figures
            as they are now.
          </Text>
          {reports && (
            <>
              <Autocomplete
                label="For which meeting"
                required
                data={MEETINGS}
                value={meeting}
                onChange={setMeeting}
              />
              <Text size="sm" c="dimmed">
                It has totals only. No member who owes is named.
              </Text>
            </>
          )}
          {kind !== "FM" && query.data && query.data.cash.difference === null && (
            <Alert color="yellow" title="Not every place is checked">
              The statement will say so instead of showing cash over or short. Count the cash and
              check the passbook first if you can.
            </Alert>
          )}
          {again && (
            <Alert color="yellow">
              {again.number} covers the same days. The new one replaces it. To print that one again,
              open it from the list.
            </Alert>
          )}
        </PaperModal>
      )}
    </>
  );
}

/** One line of the statement: in the amount column, or in the total column. */
function Line({ name, amount, total }: { name: ReactNode; amount?: ReactNode; total?: ReactNode }) {
  return (
    <Table.Tr>
      <Table.Td fw={total ? 600 : undefined}>{name}</Table.Td>
      <Table.Td ta="center" />
      <Table.Td ta="right">{amount}</Table.Td>
      <Table.Td ta="right" fw={600}>
        {total}
      </Table.Td>
    </Table.Tr>
  );
}

const Head = ({ children }: { children: ReactNode }) => (
  <Table.Tr>
    <Table.Td colSpan={4} fw={600}>
      {children}
    </Table.Td>
  </Table.Tr>
);

function Noted({ row, open, onOpen }: { row: StatementRow; open: boolean; onOpen: () => void }) {
  return (
    <>
      <Table.Tr>
        <Table.Td pl="xl">{row.name}</Table.Td>
        <Table.Td ta="center">
          <Anchor
            component="button"
            size="sm"
            aria-expanded={open}
            aria-label={`Note ${row.note}: ${row.name}`}
            onClick={onOpen}
          >
            {row.note}
          </Anchor>
        </Table.Td>
        <Table.Td ta="right">
          <Money value={row.amount} />
        </Table.Td>
        <Table.Td />
      </Table.Tr>
      {open &&
        row.items.map((i) => (
          <Table.Tr key={`${i.date} ${i.reference} ${i.particulars} ${i.amount}`}>
            <Table.Td pl={48} colSpan={2}>
              <Text size="xs">{i.particulars}</Text>
              <Text size="xs" c="dimmed">
                {[showDate(i.date), i.reference].filter(Boolean).join(", ")}
              </Text>
            </Table.Td>
            <Table.Td ta="right">
              <Text size="xs" c="dimmed">
                <Money value={i.amount} />
              </Text>
            </Table.Td>
            <Table.Td />
          </Table.Tr>
        ))}
    </>
  );
}

function Cash({ cash: c, from, to, go }: { cash: CashFlow; from: string; to: string; go: Go }) {
  const [open, setOpen] = useState<number | null>(null);
  const places = c.places.filter((p) => p.beginning || p.ending || p.checked);
  const noted = (rows: StatementRow[]) =>
    rows.map((r) => (
      <Noted
        key={r.note}
        row={r}
        open={open === r.note}
        onOpen={() => setOpen(open === r.note ? null : r.note)}
      />
    ));
  const unchecked = places.filter((p) => p.ending !== 0 && !p.checked);
  return (
    <>
      <Panel title="Statement of Cash Flows" note={`${showDate(from)} to ${showDate(to)}`}>
        <Table>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Particulars</Table.Th>
              <Table.Th ta="center">Note</Table.Th>
              <Table.Th ta="right">Amount</Table.Th>
              <Table.Th ta="right">Total</Table.Th>
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {places.map((p) => (
              <Line
                key={p.name}
                name={`${p.name}, beginning`}
                amount={<Money value={p.beginning} />}
              />
            ))}
            <Line name="Total cash balance, beginning" total={<Money value={c.beginning} />} />
            <Head>Add: cash receipts</Head>
            {noted(c.receipts)}
            <Line name="Total cash receipts" total={<Money value={c.received} />} />
            <Head>Less: cash payments</Head>
            {noted(c.projects)}
            {c.others.length > 0 && <Head>Other expenses</Head>}
            {noted(c.others)}
            <Line name="Total cash payments" total={<Money value={c.paid} />} />
            <Line name="Ending cash balance per book" total={<Money value={c.ending} />} />
          </Table.Tbody>
        </Table>
      </Panel>
      <Panel title="Actual cash" note="from the last count and passbook check">
        <Table>
          <Table.Tbody>
            {places.map((p) => (
              <Table.Tr key={p.name}>
                <Table.Td>
                  {p.name}
                  {p.checked && (
                    <Text size="xs" c="dimmed">
                      {[
                        showDate(p.checked.date),
                        p.checked.pending !== 0 &&
                          `${php(p.checked.pending)} not in the passbook yet`,
                        p.checked.note,
                      ]
                        .filter(Boolean)
                        .join(", ")}
                    </Text>
                  )}
                </Table.Td>
                <Table.Td ta="right">
                  {p.checked ? (
                    <Money value={p.checked.found} />
                  ) : p.ending === 0 ? (
                    "Empty"
                  ) : (
                    <Chip tone="warn">Not checked</Chip>
                  )}
                </Table.Td>
              </Table.Tr>
            ))}
            {c.actual !== null && (
              <Table.Tr>
                <Table.Td fw={600}>Actual ending balance</Table.Td>
                <Table.Td ta="right" fw={600}>
                  <Money value={c.actual} />
                </Table.Td>
              </Table.Tr>
            )}
            {c.difference !== null && (
              <Table.Tr>
                <Table.Td fw={600}>Cash over or short</Table.Td>
                <Table.Td ta="right">
                  {c.difference === 0 ? (
                    <Chip tone="good">Exact</Chip>
                  ) : (
                    <Chip tone="bad">
                      {php(Math.abs(c.difference))} {c.difference > 0 ? "over" : "short"}
                    </Chip>
                  )}
                </Table.Td>
              </Table.Tr>
            )}
          </Table.Tbody>
        </Table>
        {unchecked.length > 0 && (
          <Text size="sm" p="md">
            A count or passbook check holds only while nothing is recorded after it, up to{" "}
            {showDate(to)}.{" "}
            <Anchor component="button" size="sm" onClick={() => go("counts")}>
              Open Cash and passbook
            </Anchor>
          </Text>
        )}
      </Panel>
    </>
  );
}

const COLUMNS = ["opening", "received", "spent", "transferred", "closing"] as const;

function FundTable({ funds, from, to }: { funds: FundMovement[]; from: string; to: string }) {
  return (
    <Panel title="Fund Movement Report" note={`${showDate(from)} to ${showDate(to)}`}>
      <Table>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Fund</Table.Th>
            {["Beginning", "Received", "Spent", "Transfers", "Ending"].map((h) => (
              <Table.Th key={h} ta="right">
                {h}
              </Table.Th>
            ))}
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {funds.map((f) => (
            <Table.Tr key={f.name}>
              <Table.Td>
                {f.name} {f.restricted && <Chip>Restricted</Chip>}
              </Table.Td>
              {COLUMNS.map((c) => (
                <Table.Td key={c} ta="right">
                  <Money value={f[c]} />
                </Table.Td>
              ))}
            </Table.Tr>
          ))}
        </Table.Tbody>
        <Table.Tfoot>
          <Table.Tr>
            <Table.Th>Total</Table.Th>
            {COLUMNS.map((c) => (
              <Table.Th key={c} ta="right">
                <Money value={sum(funds.map((f) => f[c]))} />
              </Table.Th>
            ))}
          </Table.Tr>
        </Table.Tfoot>
      </Table>
    </Panel>
  );
}

/** What the report for a meeting adds to the statements. */
function Meeting({ from, to, go }: { from: string; to: string; go: Go }) {
  const day = today();
  const query = useQuery({
    queryKey: ["meeting", from, to, day],
    queryFn: () => api.meetingReport(from, to, day),
    placeholderData: (old) => old,
  });
  return (
    <Loaded query={query}>
      {(r) => (
        <>
          <Stats
            items={[
              ["Beginning cash", <Money key="b" value={r.cash.beginning} />],
              ["Received", <Money key="r" value={r.cash.received} />],
              ["Spent", <Money key="s" value={r.cash.paid} />],
              ["Ending cash", <Money key="e" value={r.cash.ending} />],
            ]}
          />
          <Text size="sm" c="dimmed">
            The report also lists the cash in each place, every kind of income, every project paid,
            and each fund.
          </Text>
          <BudgetTable rows={r.budgets} />
          <Panel title="Open expenses" note="as they stand now">
            <Table>
              <Table.Tbody>
                {r.open.length === 0 && <Empty columns={3}>Every expense is finished.</Empty>}
                {r.open.map((x) => (
                  <Table.Tr key={x.id}>
                    <Table.Td>
                      <Anchor component="button" size="sm" onClick={() => go("expenses", x.id)}>
                        {x.project}
                      </Anchor>
                      {x.dvNumber && (
                        <Text size="xs" c="dimmed">
                          {x.dvNumber}
                        </Text>
                      )}
                    </Table.Td>
                    <Table.Td>
                      <StageBadge stage={x.stage} />{" "}
                      {x.overdue && x.due && <Chip tone="bad">Was due {showDate(x.due)}</Chip>}
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={x.amount} />
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Panel>
          <Panel title="Unpaid promissory notes" note="as they stand now">
            <Table>
              <Table.Tbody>
                {r.notes.length === 0 && <Empty columns={3}>No promissory note is unpaid.</Empty>}
                {r.notes.map((n) => (
                  <Table.Tr key={n.kind}>
                    <Table.Td>{n.kind === "fee" ? "Department fees" : "Fines"}</Table.Td>
                    <Table.Td>
                      {n.count} unpaid
                      {n.overdue > 0 && `, ${n.overdue} overdue (${php(n.overdueAmount)})`}
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={n.amount} />
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Panel>
        </>
      )}
    </Loaded>
  );
}
