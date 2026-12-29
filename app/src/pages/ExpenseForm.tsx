// SPDX-License-Identifier: GPL-3.0-or-later
import {
  Button,
  Checkbox,
  Group,
  SegmentedControl,
  Select,
  Table,
  Text,
  Textarea,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import {
  api,
  type Expense,
  type ExpenseKind,
  type Project,
  type Resolution,
  type Settings,
} from "../api";
import { contingency, lineAmount, parseQuantity, php, quantity, sum } from "../money";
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

export interface Line {
  key: number;
  /** Of the receipt it was, in a reimbursement. */
  id: number | null;
  date: string;
  reference: string;
  /** The vendor signed a paper for it, so it stays as it is. */
  signed: boolean;
  particulars: string;
  quantity: number | null;
  unitCost: number | null;
  amount: number | null;
}

export const blank = (): Line => ({
  key: nextKey(),
  id: null,
  date: "",
  reference: "",
  signed: false,
  particulars: "",
  quantity: null,
  unitCost: null,
  amount: null,
});

const existing = (x: Expense): Line[] =>
  x.kind === "reimbursement"
    ? x.receipts.map((r) => ({
        key: nextKey(),
        id: r.id,
        date: r.date,
        reference: r.reference ?? "",
        signed: r.arNumber !== null,
        particulars: r.particulars,
        quantity: r.quantityMilli,
        unitCost: r.unitCost,
        amount: r.amount,
      }))
    : x.lines
        .filter((l) => !l.isContingency)
        .map((l) => ({
          ...blank(),
          particulars: l.particulars,
          quantity: l.quantityMilli,
          unitCost: l.unitCost,
          amount: l.amount,
        }));

/** The resolution that lets an expense be paid. Each pays for one expense. */
function ResolutionSelect({
  resolutions,
  edit,
  value,
  onChange,
  label,
}: {
  resolutions: Resolution[];
  edit: Expense | null;
  value: string | null;
  onChange: (id: string | null) => void;
  label: string;
}) {
  return (
    <Select
      label={label}
      description="Leave blank while it is only proposed"
      inputWrapperOrder={["label", "input", "description"]}
      searchable
      clearable
      disabled={Boolean(edit?.resolutionId)}
      data={resolutions
        .filter((r) => r.expenseId === null || r.expenseId === edit?.id)
        .map((r) => ({ value: String(r.id), label: `No. ${r.number}: ${r.title}` }))}
      value={value}
      onChange={onChange}
    />
  );
}

export const budgetLine = (l: Line) => ({
  particulars: l.particulars,
  quantityMilli: l.quantity,
  unitCost: l.unitCost,
  amount: l.amount ?? 0,
});

/** What the lines and their contingency come to. */
export function linesTotal(lines: Line[], reserve: boolean, bp: number) {
  const budget = sum(lines.map((l) => l.amount));
  const extra = reserve ? contingency(budget, bp) : 0;
  return { extra, total: budget + extra };
}

/** The lines of a budget, or the receipts of a reimbursement. */
export function LineEditor({
  lines,
  onChange,
  paid,
  reserve,
  onReserve,
  bp,
}: {
  lines: Line[];
  onChange: (change: (lines: Line[]) => Line[]) => void;
  paid?: boolean;
  /** Adds the contingency. */
  reserve: boolean;
  onReserve: (reserve: boolean) => void;
  bp: number;
}) {
  const { extra, total } = linesTotal(lines, reserve && !paid, bp);
  const change = (key: number, part: Partial<Line>) =>
    onChange((o) =>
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
    <Table verticalSpacing={4} withRowBorders={false}>
      <Table.Thead>
        <Table.Tr>
          {paid && <Table.Th w={150}>Date</Table.Th>}
          {paid && <Table.Th w={130}>Receipt no.</Table.Th>}
          <Table.Th>{paid ? "What was bought" : "Budget line"}</Table.Th>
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
            {paid && (
              <Table.Td>
                <DateField
                  aria-label={`Receipt date ${i + 1}`}
                  required
                  disabled={l.signed}
                  value={l.date}
                  onChange={(date) => change(l.key, { date })}
                />
              </Table.Td>
            )}
            {paid && (
              <Table.Td>
                <TextField
                  aria-label={`Receipt number ${i + 1}`}
                  placeholder={l.signed ? "Has an AR" : undefined}
                  disabled={l.signed}
                  value={l.reference}
                  onChange={(reference) => change(l.key, { reference })}
                />
              </Table.Td>
            )}
            <Table.Td>
              <TextField
                aria-label={`Particulars ${i + 1}`}
                disabled={l.signed}
                required
                value={l.particulars}
                onChange={(particulars) => change(l.key, { particulars })}
              />
            </Table.Td>
            <Table.Td>
              <ParsedField
                aria-label={`Quantity ${i + 1}`}
                disabled={l.signed}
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
                disabled={l.signed}
                value={l.unitCost}
                onChange={(unitCost) => change(l.key, { unitCost })}
              />
            </Table.Td>
            <Table.Td>
              <MoneyField
                aria-label={`Line amount ${i + 1}`}
                disabled={l.signed}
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
                disabled={lines.length === 1 || l.signed}
                aria-label={`Remove line ${i + 1}`}
                onClick={() => onChange((o) => o.filter((x) => x.key !== l.key))}
              >
                Remove
              </Button>
            </Table.Td>
          </Table.Tr>
        ))}
        <Table.Tr>
          <Table.Td colSpan={paid ? 3 : 1}>
            <Button variant="light" size="xs" onClick={() => onChange((o) => [...o, blank()])}>
              {paid ? "Add a receipt" : "Add a line"}
            </Button>
          </Table.Td>
          <Table.Td colSpan={2}>
            {!paid && (
              <Checkbox
                label={`Add contingency (${quantity(bp * 10)}%)`}
                checked={reserve}
                onChange={(e) => onReserve(e.currentTarget.checked)}
              />
            )}
          </Table.Td>
          <Table.Td ta="right" pr="lg">
            {reserve && !paid && <Money value={extra} />}
          </Table.Td>
          <Table.Td />
        </Table.Tr>
        <Table.Tr>
          <Table.Th colSpan={paid ? 5 : 3} ta="right">
            Total
          </Table.Th>
          <Table.Th ta="right" pr="lg">
            <Money value={total} />
          </Table.Th>
          <Table.Td />
        </Table.Tr>
      </Table.Tbody>
    </Table>
  );
}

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
  const [kind, setKind] = useState<ExpenseKind>(edit?.kind ?? "standard");
  const paid = kind === "reimbursement";
  const [project, setProject] = useState<string | null>(edit ? String(edit.projectId) : null);
  const [resolution, setResolution] = useState<string | null>(
    edit?.resolutionId ? String(edit.resolutionId) : null,
  );
  const [v, setV] = useState({
    payeeName: edit?.payeeName ?? "",
    payeePosition: edit?.payeePosition ?? "",
    otherProponents: edit?.otherProponents ?? "",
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
  const { total } = linesTotal(lines, reserve && !paid, bp);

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
          kind,
          parentId: null,
          projectId: Number(project),
          resolutionId: resolution ? Number(resolution) : null,
          ...v,
          lines: paid ? [] : lines.map(budgetLine),
          receipts: paid
            ? lines.map((l) => ({
                ...budgetLine(l),
                id: l.id,
                expenseId: edit?.id ?? 0,
                date: l.date,
                reference: l.reference,
              }))
            : [],
          contingency: reserve && !paid,
          shares: toShares(shares),
        });
        done("Expense saved.");
        onSaved?.(id);
      }}
    >
      {!edit && (
        <SegmentedControl
          aria-label="Kind of expense"
          data={[
            { value: "standard", label: "Release cash to be spent" },
            { value: "reimbursement", label: "Pay back someone who already paid" },
          ]}
          value={kind}
          onChange={(k) => setKind(k as ExpenseKind)}
        />
      )}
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
        <ResolutionSelect
          label={paid ? "Resolution allowing the reimbursement" : "Resolution releasing the budget"}
          resolutions={resolutions}
          edit={edit}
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
      <Group grow align="flex-start">
        <TextField
          label="Purpose"
          required
          value={v.purpose}
          onChange={(purpose) => set({ purpose })}
        />
        <Textarea
          label="Other proponents"
          description="One name per line. The liquidation report lists them after the payee."
          inputWrapperOrder={["label", "input", "description"]}
          autosize
          minRows={1}
          value={v.otherProponents}
          onChange={(e) => set({ otherProponents: e.currentTarget.value })}
        />
      </Group>

      <LineEditor
        lines={lines}
        onChange={setLines}
        paid={paid}
        reserve={reserve}
        onReserve={setReserve}
        bp={bp}
      />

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

/**
 * A payment for what the receipts of a released expense are above its release.
 * The amount, project and payee come from that expense.
 */
export function AdditionalForm({ parentId, edit, onClose, onSaved }: Props & { parentId: number }) {
  const day = today();
  const settings = useSettings();
  const resolutions = useResolutions();
  const overview = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) });
  const parent = useQuery({
    queryKey: ["liquidation", parentId, day],
    queryFn: () => api.liquidation(parentId, day),
  });
  const [resolution, setResolution] = useState<string | null>(
    edit?.resolutionId ? String(edit.resolutionId) : null,
  );
  const [purpose, setPurpose] = useState(edit?.purpose ?? "");
  const [shares, setShares] = useState<ShareRow[]>(() =>
    edit?.shares.length ? edit.shares.map((s) => shareRow(s)) : [shareRow()],
  );
  if (!settings.data || !resolutions.data || !overview.data || !parent.data) return null;
  const l = parent.data;
  const over = Math.max(0, l.spent - l.released);
  return (
    <FormModal
      title={edit ? "Edit this additional payment" : "Pay what was spent above the release"}
      submit="Save"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        const id = await api.saveExpense({
          id: edit?.id ?? null,
          kind: "supplemental",
          parentId,
          projectId: 0,
          resolutionId: resolution ? Number(resolution) : null,
          payeeName: l.payee,
          payeePosition: null,
          otherProponents: null,
          purpose,
          activityStartsOn: null,
          activityEndsOn: null,
          lines: [],
          receipts: [],
          contingency: false,
          shares: toShares(shares),
        });
        done("Additional payment saved.");
        onSaved?.(id);
      }}
    >
      <Text size="sm">
        The receipts under {l.dvNumber} come to {php(l.spent)}, and {php(l.released)} was released.{" "}
        {l.payee} is owed <b>{php(over)}</b>. It gets its own DV, and stays in the same liquidation
        report.
      </Text>
      <ResolutionSelect
        label="New resolution allowing the excess"
        resolutions={resolutions.data}
        edit={edit}
        value={resolution}
        onChange={setResolution}
      />
      <TextField
        label="Purpose"
        placeholder="Meals for more participants than planned"
        required
        value={purpose}
        onChange={setPurpose}
      />
      <Text size="sm" fw={600}>
        Which funds pay for it
      </Text>
      <ShareEditor
        funds={settings.data.funds}
        rows={shares}
        onChange={setShares}
        total={over}
        balances={new Map(overview.data.funds.map((f) => [f.id, f.cash]))}
      />
    </FormModal>
  );
}
