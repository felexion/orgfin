// SPDX-License-Identifier: GPL-3.0-or-later
import { Button, Stack, Table } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import type { Go } from "../App";
import { api } from "../api";
import { php, sum } from "../money";
import { Chip, Loaded, Money, PageTitle, Panel, Stats, today } from "../ui";
import { FundTransfer } from "./FundTransfer";

export function Funds({ go }: { go: Go }) {
  const day = today();
  const query = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) });
  return (
    <>
      <PageTitle
        title="Funds"
        prints={
          <Button variant="default" onClick={() => go("statements", undefined, "FM")}>
            Report for a period
          </Button>
        }
      >
        <FundTransfer />
      </PageTitle>
      <Loaded query={query}>
        {(o) => (
          <Stack gap="md">
            <Stats
              items={[
                ["All cash", php(o.total)],
                ...o.locations.map((l): [string, string] => [l.name, php(l.balance)]),
              ]}
            />
            <Panel title="Funds" note="cash basis">
              <Table>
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
                        {f.name} {f.restricted && <Chip>Restricted</Chip>}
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
            </Panel>
          </Stack>
        )}
      </Loaded>
    </>
  );
}
