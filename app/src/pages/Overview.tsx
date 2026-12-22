// SPDX-License-Identifier: GPL-3.0-or-later
import { Alert, Badge, Button, Card, Group, Stack, Table, Text, Title } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api } from "../api";
import { sum } from "../money";
import { Loaded, Money, PageTitle, today } from "../ui";
import { ExpenseTable } from "./Expenses";
import { OpeningModal } from "./Journal";

export function Overview({ go, hasPassphrase }: { go: Go; hasPassphrase: boolean }) {
  const day = today();
  const query = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) });
  const [opening, setOpening] = useState(false);
  return (
    <>
      <PageTitle title="Overview" />
      <Loaded query={query}>
        {(o) => (
          <Stack gap="lg">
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
                  <Text size="sm" key={r}>
                    {r}
                  </Text>
                ))}
              </Alert>
            )}
            <Group grow align="stretch">
              <Figure label="All cash" value={o.total} />
              {o.locations.map((l) => (
                <Figure key={l.id} label={l.name} value={l.balance} />
              ))}
            </Group>
            <section>
              <Title order={4} mb="xs">
                Funds
              </Title>
              <Table striped>
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Fund</Table.Th>
                    <Table.Th ta="right">Cash</Table.Th>
                    <Table.Th ta="right">Budgeted, not yet spent</Table.Th>
                    <Table.Th ta="right">Free to budget</Table.Th>
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {o.funds.map((f) => (
                    <Table.Tr key={f.id}>
                      <Table.Td>
                        {f.name}{" "}
                        {f.restricted && (
                          <Badge size="xs" color="grape" variant="light">
                            Restricted
                          </Badge>
                        )}
                      </Table.Td>
                      <Table.Td ta="right">
                        <Money value={f.cash} />
                      </Table.Td>
                      <Table.Td ta="right">
                        <Money value={f.allocated} />
                      </Table.Td>
                      <Table.Td ta="right">
                        <Money value={f.unallocated} />
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
                <Table.Tfoot>
                  <Table.Tr>
                    <Table.Th>Total</Table.Th>
                    <Table.Th ta="right">
                      <Money value={sum(o.funds.map((f) => f.cash))} />
                    </Table.Th>
                    <Table.Th ta="right">
                      <Money value={sum(o.funds.map((f) => f.allocated))} />
                    </Table.Th>
                    <Table.Th ta="right">
                      <Money value={sum(o.funds.map((f) => f.unallocated))} />
                    </Table.Th>
                  </Table.Tr>
                </Table.Tfoot>
              </Table>
            </section>
            <section>
              <Title order={4} mb="xs">
                Open expenses
              </Title>
              <ExpenseTable
                rows={o.openExpenses}
                go={go}
                empty="No expense is waiting on anything."
              />
            </section>
          </Stack>
        )}
      </Loaded>
      {opening && <OpeningModal onClose={() => setOpening(false)} />}
    </>
  );
}

function Figure({ label, value }: { label: string; value: number }) {
  return (
    <Card withBorder padding="md">
      <Text size="sm" c="dimmed">
        {label}
      </Text>
      <Text size="xl" fw={700}>
        <Money value={value} />
      </Text>
    </Card>
  );
}
