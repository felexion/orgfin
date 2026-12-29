// SPDX-License-Identifier: GPL-3.0-or-later
import { Alert, Button, Group, Stack, Table, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type ExpenseRow, type JournalEntry, type Overview as OverviewData } from "../api";
import { php, sum } from "../money";
import { Empty, Loaded, Money, PageTitle, Panel, Stats, showDate, today } from "../ui";
import { DeadlineList } from "./Calendar";
import { useSessions } from "./Enrollment";
import { ExpenseTable } from "./Expenses";
import { KINDS, OpeningModal } from "./Journal";

export function Overview({ go, hasPassphrase }: { go: Go; hasPassphrase: boolean }) {
  const day = today();
  const query = useQuery({
    queryKey: ["overview", day],
    queryFn: () => api.overview(day),
    // Without a passphrase no backup can be saved, and the notice below says so.
    select: (o) =>
      hasPassphrase ? o : { ...o, reminders: o.reminders.filter((r) => r.page !== "backup") },
  });
  const journal = useQuery({ queryKey: ["journal"], queryFn: api.journal });
  const sessions = useSessions();
  const [opening, setOpening] = useState(false);
  return (
    <>
      <PageTitle title="Overview" />
      <Loaded query={query}>
        {(o) => (
          <Stack gap="md">
            {o.canOpenBalances && !o.hasOpeningBalances && (
              <Alert title="Start with what the organization already has">
                <Stack align="flex-start" gap="xs">
                  <Text size="sm">
                    Enter each fund's opening balance and where the money is kept. This can be done
                    only before the first income or expense.
                  </Text>
                  <Button size="xs" onClick={() => setOpening(true)}>
                    Enter opening balances
                  </Button>
                </Stack>
              </Alert>
            )}
            {!hasPassphrase && (
              <Alert color="orange" title="These books have no backup yet">
                <Stack align="flex-start" gap="xs">
                  <Text size="sm">
                    Set a backup passphrase, so a lost or broken laptop doesn't take the records
                    with it.
                  </Text>
                  <Button size="xs" color="orange" onClick={() => go("backup")}>
                    Set up backups
                  </Button>
                </Stack>
              </Alert>
            )}
            {o.reminders.length > 0 && (
              <Alert color="yellow" title="Reminders">
                {o.reminders.map((r) => (
                  <Group key={r.text} justify="space-between" gap="xs" wrap="nowrap" py={2}>
                    <Text size="sm">{r.text}</Text>
                    <Button
                      size="compact-xs"
                      variant="default"
                      style={{ flex: "none" }}
                      aria-label={`Go to: ${r.text}`}
                      onClick={() => go(r.page, r.id ?? undefined)}
                    >
                      Go there
                    </Button>
                  </Group>
                ))}
              </Alert>
            )}
            <Stats
              items={[
                ["Total cash, all places", php(o.total)],
                ["DVs waiting for release", waiting(o.openExpenses)],
                ["Members enrolled", sessions.data ? sum(sessions.data.map((s) => s.members)) : ""],
                ["Reminders", o.reminders.length],
              ]}
            />
            {o.week.length > 0 && (
              <Panel
                title="Due this week"
                note={
                  <Button size="compact-xs" variant="subtle" onClick={() => go("calendar")}>
                    See the calendar
                  </Button>
                }
              >
                <DeadlineList rows={o.week} go={go} />
              </Panel>
            )}
            <div className="grid2">
              <Panel title="Recent activity" note="newest first">
                <Activity entries={journal.data ?? []} />
              </Panel>
              <Panel title="Fund balances" note="cash basis">
                <Balances funds={o.funds} />
              </Panel>
            </div>
            <Panel title="Open expenses">
              <ExpenseTable
                list="open expenses"
                rows={o.openExpenses}
                go={go}
                empty="No expense is waiting on anything."
              />
            </Panel>
          </Stack>
        )}
      </Loaded>
      {opening && <OpeningModal onClose={() => setOpening(false)} />}
    </>
  );
}

const waiting = (rows: ExpenseRow[]) =>
  rows.filter((x) => ["dv_issued", "dv_signed", "cash_withdrawn"].includes(x.stage)).length;

function Balances({ funds }: { funds: OverviewData["funds"] }) {
  const most = Math.max(1, ...funds.map((f) => f.cash));
  return funds.map((f) => (
    <div className="fund" key={f.id}>
      <div className="row">
        <span>{f.name}</span>
        <Money value={f.cash} />
      </div>
      <div className="bar">
        <span style={{ width: `${Math.max(0, (f.cash / most) * 100)}%` }} />
      </div>
    </div>
  ));
}

/** What an entry put in or took out of all the funds. A move between places or between funds
 * changes no total, so it shows what moved. */
function net(e: JournalEntry): number {
  return (
    sum(e.lines.filter((l) => l.fund).map((l) => l.amount)) ||
    sum(e.lines.map((l) => Math.max(0, l.amount)))
  );
}

function Activity({ entries }: { entries: JournalEntry[] }) {
  return (
    <Table>
      <Table.Thead>
        <Table.Tr>
          <Table.Th>Date</Table.Th>
          <Table.Th>Entry</Table.Th>
          <Table.Th ta="right">Amount</Table.Th>
        </Table.Tr>
      </Table.Thead>
      <Table.Tbody>
        {entries.length === 0 && <Empty columns={3}>Nothing is recorded yet.</Empty>}
        {entries.slice(0, 8).map((e) => (
          <Table.Tr key={e.id}>
            <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(e.date)}</Table.Td>
            <Table.Td>
              {KINDS[e.kind] ?? e.kind}
              <Text size="xs" c="dimmed">
                {e.dvNumber
                  ? `${e.dvNumber} ${e.project}`
                  : (e.pcvNumber ??
                    e.category ??
                    (e.resolution ? `Resolution No. ${e.resolution}` : e.reason))}
              </Text>
            </Table.Td>
            <Table.Td ta="right">
              <Money value={net(e)} />
            </Table.Td>
          </Table.Tr>
        ))}
      </Table.Tbody>
    </Table>
  );
}
