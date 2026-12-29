// SPDX-License-Identifier: GPL-3.0-or-later
// Moving money from some funds to others, as a resolution says.

import { Alert, Button, Group, Select, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api } from "../api";
import { php } from "../money";
import {
  DateField,
  done,
  FormModal,
  MoneyField,
  ShareEditor,
  type ShareRow,
  shareRow,
  today,
  toShares,
  useSettings,
} from "../ui";
import { useResolutions } from "./Resolutions";

/** The button, and the form behind it. */
export function FundTransfer() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant="default" onClick={() => setOpen(true)}>
        Move money between funds
      </Button>
      {open && <Transfer onClose={() => setOpen(false)} />}
    </>
  );
}

function Transfer({ onClose }: { onClose: () => void }) {
  const day = today();
  const settings = useSettings().data;
  const resolutions = useResolutions().data ?? [];
  const overview = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) }).data;
  const [resolution, setResolution] = useState<string | null>(null);
  const [date, setDate] = useState(day);
  const [amount, setAmount] = useState<number | null>(null);
  const [from, setFrom] = useState<ShareRow[]>(() => [shareRow()]);
  const [to, setTo] = useState<ShareRow[]>(() => [shareRow()]);
  const [warnings, setWarnings] = useState<string[]>([]);
  // Any edit makes earlier warnings stale, so it has to be checked again.
  const edit =
    <T,>(set: (v: T) => void) =>
    (v: T) => {
      setWarnings([]);
      set(v);
    };
  const funds = settings?.funds ?? [];
  const balances = new Map(overview?.funds.map((f) => [f.id, f.cash]));
  return (
    <FormModal
      title="Move money between funds"
      submit={warnings.length ? "Record it anyway" : "Record"}
      size="xl"
      onClose={onClose}
      onSubmit={async () => {
        if (!resolution) throw new Error("Choose the resolution.");
        if (!amount) throw new Error("Type the amount to move.");
        const input = {
          resolutionId: Number(resolution),
          date,
          from: toShares(from),
          to: toShares(to),
        };
        if ([input.from, input.to].some((s) => s.reduce((n, x) => n + x.amount, 0) !== amount))
          throw new Error(`Both lists of funds must add up to ${php(amount)}.`);
        if (warnings.length === 0) {
          const found = await api.transferFunds(input, false);
          if (found.length) {
            setWarnings(found);
            return false;
          }
        }
        await api.transferFunds(input, true);
        done(`${php(amount)} moved between funds.`);
      }}
    >
      <Text size="sm">
        Only a resolution can do this. Copy the amount of each fund from it. The cash stays where it
        is, and only the funds change.
      </Text>
      <Group grow align="flex-start">
        <Select
          label="By resolution"
          required
          searchable
          data={resolutions.map((r) => ({
            value: String(r.id),
            label: `No. ${r.number}: ${r.title}`,
          }))}
          nothingFoundMessage="Add the resolution first, on the Resolutions page."
          value={resolution}
          onChange={edit(setResolution)}
        />
        <DateField label="Date" required value={date} onChange={edit(setDate)} />
        <MoneyField label="Amount" required value={amount} onChange={edit(setAmount)} />
      </Group>
      <Text size="sm" fw={600}>
        Take it from
      </Text>
      <ShareEditor
        funds={funds}
        rows={from}
        onChange={edit(setFrom)}
        total={amount ?? 0}
        balances={balances}
      />
      <Text size="sm" fw={600}>
        Give it to
      </Text>
      <ShareEditor
        funds={funds}
        rows={to}
        onChange={edit(setTo)}
        total={amount ?? 0}
        balances={balances}
      />
      {warnings.length > 0 && (
        <Alert color="yellow" title="Check this first">
          {warnings.map((w) => (
            <Text size="sm" key={w}>
              {w}
            </Text>
          ))}
        </Alert>
      )}
    </FormModal>
  );
}
