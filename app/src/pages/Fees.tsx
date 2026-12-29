// SPDX-License-Identifier: GPL-3.0-or-later
// This semester's fees, and the funds each one is split into.

import { Alert, Button, Group, Select, Stack, Table, Text } from "@mantine/core";
import { useState } from "react";
import { api, type FeeItem, type FeeSchedule } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  done,
  Money,
  MoneyField,
  nextKey,
  Panel,
  Problem,
  type ShareRow,
  shareRow,
  TextField,
  toShares,
  useAction,
  useSettings,
} from "../ui";

export function Fees({ schedule }: { schedule: FeeSchedule }) {
  return schedule.locked ? (
    <FixedFees items={schedule.items} />
  ) : (
    <FeeForm items={schedule.items} />
  );
}

function FixedFees({ items }: { items: FeeItem[] }) {
  const funds = useSettings().data?.funds;
  return (
    <Stack>
      <Text size="sm" c="dimmed">
        Members have already paid by these fees, so they stay the same until next semester.
      </Text>
      {items.map((i) => (
        <Panel
          key={i.id}
          title={i.name}
          note={
            <Group gap="sm">
              {i.optional && <Chip>Optional</Chip>}
              <Money value={sum(i.parts.map((p) => p.amount))} fw={600} />
            </Group>
          }
        >
          <Table>
            <Table.Tbody>
              {i.parts.map((p) => (
                <Table.Tr key={p.fundId}>
                  <Table.Td>{funds?.find((f) => f.id === p.fundId)?.name}</Table.Td>
                  <Table.Td ta="right">
                    <Money value={p.amount} />
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Panel>
      ))}
    </Stack>
  );
}

export interface Draft {
  key: number;
  name: string;
  optional: boolean;
  parts: ShareRow[];
}

export const draft = (item?: FeeItem, optional = false): Draft => ({
  key: nextKey(),
  name: item?.name ?? (optional ? "" : "Membership fee"),
  optional: item?.optional ?? optional,
  parts: item ? item.parts.map(shareRow) : [shareRow()],
});

export const toFees = (rows: Draft[]): FeeItem[] =>
  rows.map((r) => ({
    id: null,
    name: r.name,
    optional: r.optional,
    parts: toShares(r.parts),
  }));

function FeeForm({ items }: { items: FeeItem[] }) {
  const [rows, setRows] = useState<Draft[]>(() =>
    items.length ? items.map((i) => draft(i)) : [draft()],
  );
  const { busy, error, run } = useAction();
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        const ok = await run(async () => api.saveFeeSchedule(toFees(rows)));
        if (ok) done("Fees saved.");
      }}
    >
      <Stack maw={760}>
        <Alert>
          <Text size="sm">
            Every payment is split into the funds by these amounts. The fees can change until the
            first member pays, and then stay fixed for the semester.
          </Text>
        </Alert>
        <FeeFields rows={rows} onChange={setRows} />
        <Group>
          <Button type="submit" loading={busy}>
            Save the fees
          </Button>
          <Button variant="default" onClick={() => setRows((o) => [...o, draft(undefined, true)])}>
            Add an optional item
          </Button>
        </Group>
        <Problem text={error} />
      </Stack>
    </form>
  );
}

/** What each fee is called, and which funds it goes to. */
export function FeeFields({
  rows,
  onChange,
}: {
  rows: Draft[];
  onChange: (rows: Draft[]) => void;
}) {
  const funds = (useSettings().data?.funds ?? []).filter((f) => !f.restricted);
  const change = (key: number, part: Partial<Draft>) =>
    onChange(rows.map((r) => (r.key === key ? { ...r, ...part } : r)));
  return (
    <>
      {rows.map((r) => (
        <Panel
          key={r.key}
          pad
          title={r.optional ? "Optional item" : "Fee every member pays"}
          note={
            <Group gap="sm">
              <Text span size="sm" fw={600} className="num">
                {php(sum(r.parts.map((p) => p.amount)))}
              </Text>
              {(r.optional || rows.filter((x) => !x.optional).length > 1) && (
                <Button
                  size="compact-sm"
                  variant="subtle"
                  color="gray"
                  onClick={() => onChange(rows.filter((x) => x.key !== r.key))}
                >
                  Remove
                </Button>
              )}
            </Group>
          }
        >
          <Stack gap="sm">
            <TextField
              label="Name"
              required
              placeholder={r.optional ? "Department shirt" : ""}
              value={r.name}
              onChange={(name) => change(r.key, { name })}
            />
            {r.parts.map((p, i) => {
              const edit = (part: Partial<ShareRow>) =>
                change(r.key, {
                  parts: r.parts.map((x) => (x.key === p.key ? { ...x, ...part } : x)),
                });
              return (
                <Group key={p.key} gap="xs" wrap="nowrap">
                  <Select
                    aria-label={`${r.name} fund ${i + 1}`}
                    placeholder="Goes to this fund"
                    searchable
                    style={{ flex: 1 }}
                    data={funds.map((f) => ({ value: String(f.id), label: f.name }))}
                    value={p.fundId}
                    onChange={(fundId) => edit({ fundId })}
                  />
                  <MoneyField
                    aria-label={`${r.name} amount ${i + 1}`}
                    w={150}
                    value={p.amount}
                    onChange={(amount) => edit({ amount })}
                  />
                  <Button
                    variant="subtle"
                    color="gray"
                    size="compact-sm"
                    disabled={r.parts.length === 1}
                    aria-label={`Remove fund ${i + 1} of ${r.name}`}
                    onClick={() => change(r.key, { parts: r.parts.filter((x) => x.key !== p.key) })}
                  >
                    Remove
                  </Button>
                </Group>
              );
            })}
            <Group>
              <Button
                size="xs"
                variant="light"
                onClick={() => change(r.key, { parts: [...r.parts, shareRow()] })}
              >
                Add a fund
              </Button>
            </Group>
          </Stack>
        </Panel>
      ))}
    </>
  );
}
