// SPDX-License-Identifier: GPL-3.0-or-later
import { Button, Checkbox, Group, Select, Table, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type Expense, type Project, type Resolution, type Settings } from "../api";
import { contingency, lineAmount, parseQuantity, quantity, sum } from "../money";
import {
  DateField,
  done,
  FormModal,
  Money,
  MoneyField,
  nextKey,
  ParsedField,
  ShareEditor,
  type ShareRow,
  shareRow,
  TextField,
  today,
  toShares,
  useSettings,
} from "../ui";
import { useProjects, useResolutions } from "./Resolutions";

interface Props {
  /** The expense to edit, or null for a new one. */
  edit: Expense | null;
  onClose: () => void;
  onSaved?: (id: number) => void;
}

export function ExpenseForm(props: Props) {
  const day = today();
  const settings = useSettings();
  const projects = useProjects();
  const resolutions = useResolutions();
  const overview = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) });
  if (!settings.data || !projects.data || !resolutions.data || !overview.data) return null;
  return (
    <Fields
      {...props}
      settings={settings.data}
      projects={projects.data}
      resolutions={resolutions.data}
      balances={new Map(overview.data.funds.map((f) => [f.id, f.cash]))}
    />
  );
}

interface Line {
  key: number;
  particulars: string;
  quantity: number | null;
  unitCost: number | null;
  amount: number | null;
}

const blank = (): Line => ({
  key: nextKey(),
  particulars: "",
  quantity: null,
  unitCost: null,
  amount: null,
});

const existing = (x: Expense): Line[] =>
  x.lines
    .filter((l) => !l.isContingency)
    .map((l) => ({
      key: nextKey(),
      particulars: l.particulars,
      quantity: l.quantityMilli,
      unitCost: l.unitCost,
      amount: l.amount,
    }));

function Fields({
  edit,
  settings,
  projects,
  resolutions,
  balances,
  onClose,
  onSaved,
}: Props & {
  settings: Settings;
  projects: Project[];
  resolutions: Resolution[];
  balances: Map<number, number>;
}) {
  const [project, setProject] = useState<string | null>(edit ? String(edit.projectId) : null);
  const [resolution, setResolution] = useState<string | null>(
    edit?.resolutionId ? String(edit.resolutionId) : null,
  );
  const [v, setV] = useState({
    payeeName: edit?.payeeName ?? "",
    payeePosition: edit?.payeePosition ?? "",
    purpose: edit?.purpose ?? "",
    activityStartsOn: edit?.activityStartsOn ?? "",
    activityEndsOn: edit?.activityEndsOn ?? "",
  });
  const set = (part: Partial<typeof v>) => setV((o) => ({ ...o, ...part }));
  const [lines, setLines] = useState<Line[]>(() => (edit ? existing(edit) : [blank()]));
  const [reserve, setReserve] = useState(edit?.lines.some((l) => l.isContingency) ?? false);
  const [shares, setShares] = useState<ShareRow[]>(() =>
    edit?.shares.length ? edit.shares.map((s) => shareRow(s)) : [shareRow()],
  );
  const bp = settings.organization.contingencyBp;
  const budget = sum(lines.map((l) => l.amount));
  const extra = reserve ? contingency(budget, bp) : 0;
  const total = budget + extra;

  function pickProject(id: string | null) {
    setProject(id);
    const p = projects.find((x) => String(x.id) === id);
    if (!p) return;
    set({
      payeeName: v.payeeName || (p.proponentName ?? ""),
      payeePosition: v.payeePosition || (p.proponentPosition ?? ""),
      activityStartsOn: v.activityStartsOn || (p.startsOn ?? ""),
      activityEndsOn: v.activityEndsOn || (p.endsOn ?? ""),
    });
    // What the body set aside is the natural charging.
    const budgeted = p.funds.filter((f) => f.remaining > 0);
    if (budgeted.length && !shares.some((s) => s.amount))
      setShares(budgeted.map((f) => shareRow({ fundId: f.fundId, amount: f.remaining })));
  }

  const change = (key: number, part: Partial<Line>) =>
    setLines((o) =>
      o.map((l) => {
        if (l.key !== key) return l;
        const next = { ...l, ...part };
        // Quantity times unit cost fills the amount until it is typed over.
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
    <FormModal
      title={edit ? "Edit this expense" : "New expense"}
      submit="Save"
      size="68rem"
      onClose={onClose}
      onSubmit={async () => {
        if (!project) throw new Error("Choose a project.");
        const id = await api.saveExpense({
          id: edit?.id ?? null,
          projectId: Number(project),
          resolutionId: resolution ? Number(resolution) : null,
          ...v,
          lines: lines.map((l) => ({
            particulars: l.particulars,
            quantityMilli: l.quantity,
            unitCost: l.unitCost,
            amount: l.amount ?? 0,
          })),
          contingency: reserve,
          shares: toShares(shares),
        });
        done("Expense saved.");
        onSaved?.(id);
      }}
    >
      <Group grow align="flex-start">
        <Select
          label="Project"
          required
          searchable
          disabled={edit !== null}
          data-autofocus
          data={projects.map((p) => ({ value: String(p.id), label: p.name }))}
          value={project}
          onChange={pickProject}
        />
        <Select
          label="Resolution releasing the budget"
          description="Leave blank while it is only proposed"
          inputWrapperOrder={["label", "input", "description"]}
          searchable
          clearable
          disabled={Boolean(edit?.resolutionId)}
          data={resolutions
            .filter((r) => r.expenseId === null || r.expenseId === edit?.id)
            .map((r) => ({ value: String(r.id), label: `No. ${r.number}: ${r.title}` }))}
          value={resolution}
          onChange={setResolution}
        />
      </Group>
      <Group grow>
        <TextField
          label="Payee"
          required
          value={v.payeeName}
          onChange={(payeeName) => set({ payeeName })}
        />
        <TextField
          label="Payee's position"
          value={v.payeePosition}
          onChange={(payeePosition) => set({ payeePosition })}
        />
        <DateField
          label="Activity starts"
          value={v.activityStartsOn}
          onChange={(activityStartsOn) => set({ activityStartsOn })}
        />
        <DateField
          label="Activity ends"
          value={v.activityEndsOn}
          onChange={(activityEndsOn) => set({ activityEndsOn })}
        />
      </Group>
      <TextField
        label="Purpose"
        required
        value={v.purpose}
        onChange={(purpose) => set({ purpose })}
      />

      <Table verticalSpacing={4} withRowBorders={false}>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Budget line</Table.Th>
            <Table.Th w={100} ta="right">
              Quantity
            </Table.Th>
            <Table.Th w={140} ta="right">
              Unit cost
            </Table.Th>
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
                <ParsedField
                  aria-label={`Quantity ${i + 1}`}
                  value={l.quantity}
                  onChange={(q) => change(l.key, { quantity: q })}
                  parse={parseQuantity}
                  format={quantity}
                  problem="Type a number, such as 10 or 1.5"
                />
              </Table.Td>
              <Table.Td>
                <MoneyField
                  aria-label={`Unit cost ${i + 1}`}
                  value={l.unitCost}
                  onChange={(unitCost) => change(l.key, { unitCost })}
                />
              </Table.Td>
              <Table.Td>
                <MoneyField
                  aria-label={`Line amount ${i + 1}`}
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
            <Table.Td colSpan={2}>
              <Checkbox
                label={`Add contingency (${quantity(bp * 10)}%)`}
                checked={reserve}
                onChange={(e) => setReserve(e.currentTarget.checked)}
              />
            </Table.Td>
            <Table.Td ta="right" pr="lg">
              {reserve && <Money value={extra} />}
            </Table.Td>
            <Table.Td />
          </Table.Tr>
          <Table.Tr>
            <Table.Th colSpan={3} ta="right">
              Total
            </Table.Th>
            <Table.Th ta="right" pr="lg">
              <Money value={total} />
            </Table.Th>
            <Table.Td />
          </Table.Tr>
        </Table.Tbody>
      </Table>

      <Text size="sm" fw={600}>
        Which funds pay for it
      </Text>
      <ShareEditor
        funds={settings.funds}
        rows={shares}
        onChange={setShares}
        total={total}
        balances={balances}
      />
    </FormModal>
  );
}
