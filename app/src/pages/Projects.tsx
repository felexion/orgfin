// SPDX-License-Identifier: GPL-3.0-or-later
// The semester's projects: the development plan, and budget against actual.

import {
  Alert,
  Autocomplete,
  Button,
  Group,
  Select,
  Stack,
  Table,
  Tabs,
  Text,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { Fragment, type ReactNode, useState } from "react";
import {
  api,
  type Plan,
  type PlanItem,
  type ProjectBudget,
  type ProjectInput,
  type Settings,
} from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  done,
  Empty,
  FormModal,
  Loaded,
  Money,
  nextKey,
  PageTitle,
  Panel,
  Problem,
  ShareEditor,
  type ShareRow,
  shareRow,
  showDate,
  TextField,
  today,
  toShares,
  useAction,
  useClosed,
  useSettings,
} from "../ui";
import { DocumentButtons } from "./Documents";
import { blank, budgetLine, type Line, LineEditor, linesTotal } from "./ExpenseForm";
import { PaperModal } from "./Papers";
import { useResolutions } from "./Resolutions";

const NO_COMMITTEE = "Other expenses";

type Dialog =
  | { is: "project" }
  | { is: "item"; edit: PlanItem | null }
  | { is: "remove"; item: PlanItem }
  | { is: "rename"; committee: string }
  | { is: "adopt" }
  | { is: "reopen" }
  | { is: "print" };

export function Projects({ tab }: { tab: string | undefined }) {
  const plan = useQuery({ queryKey: ["plan"], queryFn: api.plan });
  const budgets = useQuery({ queryKey: ["budgets"], queryFn: api.budgets });
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const close = () => setDialog(null);
  return (
    <>
      <PageTitle title="Projects">
        <Button variant="default" onClick={() => setDialog({ is: "project" })}>
          Add a project outside the plan
        </Button>
      </PageTitle>
      <Tabs defaultValue={tab === "plan" ? "plan" : "budgets"} keepMounted={false}>
        <Tabs.List mb="sm">
          <Tabs.Tab value="budgets">Budget against actual</Tabs.Tab>
          <Tabs.Tab value="plan">Development plan</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="budgets">
          <Loaded query={budgets}>{(rows) => <BudgetTable rows={rows} />}</Loaded>
        </Tabs.Panel>
        <Tabs.Panel value="plan">
          <Loaded query={plan}>{(p) => <PlanView plan={p} open={setDialog} />}</Loaded>
        </Tabs.Panel>
      </Tabs>
      {dialog?.is === "project" && <ProjectModal onClose={close} />}
      {dialog?.is === "item" && <ItemForm edit={dialog.edit} plan={plan.data} onClose={close} />}
      {dialog?.is === "remove" && <RemoveModal item={dialog.item} onClose={close} />}
      {dialog?.is === "rename" && <RenameModal committee={dialog.committee} onClose={close} />}
      {dialog?.is === "adopt" && <AdoptModal onClose={close} />}
      {dialog?.is === "reopen" && <ReopenModal onClose={close} />}
      {dialog?.is === "print" && (
        <PaperModal
          title="Development plan"
          submit="Make the plan"
          what="plan"
          roles={["treasurer", "auditor", "president", "adviser"]}
          from={plan.data?.adoptedOn ?? undefined}
          issue={api.issuePlan}
          onClose={close}
        >
          <Text size="sm">
            The projects by committee with their budgets and funds, the enrollment fees, and the
            lines of each budget.
            {plan.data?.document && ` It replaces ${plan.data.document.number}.`}
          </Text>
        </PaperModal>
      )}
    </>
  );
}

/** Rows under the heading of their committee, in the order they come. */
function byCommittee<T extends { committee: string | null }>(rows: T[]) {
  const groups: { name: string | null; rows: T[] }[] = [];
  for (const row of rows) {
    const last = groups.at(-1);
    if (last && last.name === row.committee) last.rows.push(row);
    else groups.push({ name: row.committee, rows: [row] });
  }
  return groups;
}

const FIGURES = ["budget", "released", "returned", "liquidated", "left"] as const;

/** Budget against actual, one row for each project. */
export function BudgetTable({ rows }: { rows: ProjectBudget[] }) {
  const planned = rows.some((r) => r.planned && r.kind === "activity");
  const groups = byCommittee(rows);
  const headed = rows.some((r) => r.committee);
  return (
    <Panel title="Budget against actual">
      <Table>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Project</Table.Th>
            {["Budget", "Released", "Returned", "Liquidated", "Not spent"].map((h) => (
              <Table.Th key={h} ta="right">
                {h}
              </Table.Th>
            ))}
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.length === 0 && <Empty columns={6}>No projects yet.</Empty>}
          {groups.map((g) => (
            <Fragment key={g.name ?? NO_COMMITTEE}>
              {headed && (
                <Table.Tr>
                  <Table.Td colSpan={6} fw={600}>
                    {g.name ?? NO_COMMITTEE}
                  </Table.Td>
                </Table.Tr>
              )}
              {g.rows.map((r) => (
                <Table.Tr key={r.id} style={{ verticalAlign: "top" }}>
                  <Table.Td pl={headed ? "xl" : undefined}>
                    {r.name} {r.left < 0 && <Chip tone="bad">Overspent</Chip>}{" "}
                    {planned && !r.planned && r.kind === "activity" && <Chip>Added later</Chip>}
                    {r.left > 0 && r.left > r.setAside && (
                      <Text size="xs" c="dimmed">
                        {php(r.left - r.setAside)} of what was not spent is back in its fund
                      </Text>
                    )}
                    {r.budget === 0 && r.released === 0 && (
                      <Text size="xs" c="dimmed">
                        No budget yet
                      </Text>
                    )}
                  </Table.Td>
                  {FIGURES.map((k) => (
                    <Table.Td key={k} ta="right">
                      <Money value={r[k]} />
                    </Table.Td>
                  ))}
                </Table.Tr>
              ))}
            </Fragment>
          ))}
        </Table.Tbody>
        {rows.length > 0 && (
          <Table.Tfoot>
            <Table.Tr>
              <Table.Th>Total</Table.Th>
              {FIGURES.map((k) => (
                <Table.Th key={k} ta="right">
                  <Money value={sum(rows.map((r) => r[k]))} />
                </Table.Th>
              ))}
            </Table.Tr>
          </Table.Tfoot>
        )}
      </Table>
      <Text size="sm" c="dimmed" p="md">
        Released is the cash that went out, and returned is what came back. Liquidated is what the
        liquidation reports show with receipts.
      </Text>
    </Panel>
  );
}

function PlanView({ plan: p, open }: { plan: Plan; open: (dialog: Dialog) => void }) {
  const closed = useClosed();
  const settings = useSettings();
  const { busy, error, run } = useAction();
  const fund = (id: number) => settings.data?.funds.find((f) => f.id === id)?.name ?? "";
  const draft = p.adoptedOn === null;
  const change = draft && !closed;
  const button = (label: string, what: string, dialog: Dialog) => (
    <Button
      size="compact-xs"
      variant="subtle"
      aria-label={`${label} ${what}`}
      onClick={() => open(dialog)}
    >
      {label}
    </Button>
  );
  return (
    <Stack gap="md">
      <Group justify="space-between">
        <Text size="sm">
          {draft && closed ? null : draft ? (
            <>
              <Chip tone="warn">Not adopted</Chip> Its budgets count once the plan is adopted.
            </>
          ) : (
            <>
              <Chip tone="good">Adopted</Chip> On {showDate(p.adoptedOn)}
              {p.resolution && `, by Resolution No. ${p.resolution}`}. Each project still needs its
              own resolution before its money is released.
            </>
          )}
        </Text>
        <Group gap="xs">
          {change && (
            <Button variant="default" onClick={() => open({ is: "item", edit: null })}>
              Add a project to the plan
            </Button>
          )}
          {p.items.length > 0 && draft && (
            <Button
              variant="default"
              disabled={busy}
              onClick={() => run(() => api.previewPlan(today()))}
            >
              Open a draft to print
            </Button>
          )}
          {p.items.length > 0 && change && (
            <Button onClick={() => open({ is: "adopt" })}>Adopt the plan</Button>
          )}
          {!draft && !closed && (
            <Button variant="default" onClick={() => open({ is: "reopen" })}>
              Reopen the plan
            </Button>
          )}
          {!draft && <Button onClick={() => open({ is: "print" })}>Print the plan</Button>}
        </Group>
      </Group>
      <Problem text={error} />
      <Panel title="Development plan" note={p.items.length > 0 ? php(p.total) : undefined}>
        <Table>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Project</Table.Th>
              <Table.Th>Fund</Table.Th>
              <Table.Th ta="right">Budget</Table.Th>
              {change && <Table.Th />}
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {p.items.length === 0 && (
              <Empty columns={4}>
                {closed
                  ? "No development plan was recorded."
                  : "No project is on the plan yet. Add what was agreed on at the semestral planning."}
              </Empty>
            )}
            {byCommittee(p.items).map((g) => (
              <Fragment key={g.name ?? NO_COMMITTEE}>
                <Table.Tr>
                  <Table.Td colSpan={2} fw={600}>
                    {g.name ?? NO_COMMITTEE}{" "}
                    {change &&
                      g.name &&
                      button("Rename", g.name, { is: "rename", committee: g.name })}
                  </Table.Td>
                  <Table.Td ta="right" fw={600}>
                    <Money value={sum(g.rows.map((i) => i.total))} />
                  </Table.Td>
                  {change && <Table.Td />}
                </Table.Tr>
                {g.rows.map((i) => (
                  <Table.Tr key={i.id} style={{ verticalAlign: "top" }}>
                    <Table.Td pl="xl">
                      {i.name}
                      {(i.startsOn || i.endsOn) && (
                        <Text size="xs" c="dimmed">
                          {[...new Set([i.startsOn, i.endsOn])]
                            .filter(Boolean)
                            .map(showDate)
                            .join(" to ")}
                        </Text>
                      )}
                    </Table.Td>
                    <Table.Td>
                      {i.shares.map((s) => (
                        <Text size="sm" key={s.fundId}>
                          {fund(s.fundId)}
                          {i.shares.length > 1 && `, ${php(s.amount)}`}
                        </Text>
                      ))}
                    </Table.Td>
                    <Table.Td ta="right">
                      <Money value={i.total} />
                    </Table.Td>
                    {change && (
                      <Table.Td ta="right" style={{ whiteSpace: "nowrap" }}>
                        {button("Edit", i.name, { is: "item", edit: i })}
                        {button("Remove", i.name, { is: "remove", item: i })}
                      </Table.Td>
                    )}
                  </Table.Tr>
                ))}
              </Fragment>
            ))}
          </Table.Tbody>
        </Table>
      </Panel>
      {p.funds.length > 0 && (
        <Panel title="Charged to each fund">
          <Table>
            <Table.Thead>
              <Table.Tr>
                <Table.Th>Fund</Table.Th>
                <Table.Th ta="right">In the plan</Table.Th>
                <Table.Th ta="right">Holds now</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {p.funds.map((f) => (
                <Table.Tr key={f.id}>
                  <Table.Td>{f.name}</Table.Td>
                  <Table.Td ta="right">
                    <Money value={f.planned} />
                  </Table.Td>
                  <Table.Td ta="right">
                    <Money value={f.cash} />
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Panel>
      )}
      {p.document && (
        <Panel title="Printed plan" note={p.document.number} pad>
          <DocumentButtons id={p.document.documentId} number={p.document.number} what="plan" />
        </Panel>
      )}
    </Stack>
  );
}

const details = (p: ProjectInput | null) => ({
  name: p?.name ?? "",
  proposalNo: p?.proposalNo ?? "",
  proponentName: p?.proponentName ?? "",
  proponentPosition: p?.proponentPosition ?? "",
  startsOn: p?.startsOn ?? "",
  endsOn: p?.endsOn ?? "",
});
type Details = ReturnType<typeof details>;

function DetailFields({
  value: v,
  set,
  beside,
}: {
  value: Details;
  set: (part: Partial<Details>) => void;
  /** Goes next to the name. */
  beside?: ReactNode;
}) {
  return (
    <>
      <Group grow align="flex-start">
        <TextField
          label="Project or activity"
          required
          data-autofocus
          value={v.name}
          onChange={(name) => set({ name })}
        />
        {beside}
      </Group>
      <Group grow>
        <TextField
          label="Proponent"
          value={v.proponentName}
          onChange={(proponentName) => set({ proponentName })}
        />
        <TextField
          label="Proponent's position"
          value={v.proponentPosition}
          onChange={(proponentPosition) => set({ proponentPosition })}
        />
      </Group>
      <Group grow>
        <TextField
          label="Proposal number"
          value={v.proposalNo}
          onChange={(proposalNo) => set({ proposalNo })}
        />
        <DateField
          label="Starts on"
          value={v.startsOn}
          onChange={(startsOn) => set({ startsOn })}
        />
        <DateField label="Ends on" value={v.endsOn} onChange={(endsOn) => set({ endsOn })} />
      </Group>
    </>
  );
}

function ProjectModal({ onClose }: { onClose: () => void }) {
  const [v, setV] = useState(() => details(null));
  return (
    <FormModal
      title="Add a project outside the plan"
      submit="Save"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        await api.createProject(v);
        done("Project saved.");
      }}
    >
      <Text size="sm">
        For what came up after the plan, or if there is no plan. Its budget is set by a resolution,
        on the Resolutions page.
      </Text>
      <DetailFields value={v} set={(part) => setV((o) => ({ ...o, ...part }))} />
    </FormModal>
  );
}

function ItemForm(props: { edit: PlanItem | null; plan: Plan | undefined; onClose: () => void }) {
  const settings = useSettings().data;
  return settings ? <ItemFields {...props} settings={settings} /> : null;
}

function ItemFields({
  edit,
  plan,
  settings,
  onClose,
}: {
  edit: PlanItem | null;
  plan: Plan | undefined;
  settings: Settings;
  onClose: () => void;
}) {
  const [v, setV] = useState(() => details(edit));
  const [committee, setCommittee] = useState(edit?.committee ?? "");
  const [lines, setLines] = useState<Line[]>(() =>
    edit?.lines.length
      ? edit.lines.map((l) => ({
          ...blank(),
          key: nextKey(),
          particulars: l.particulars,
          quantity: l.quantityMilli,
          unitCost: l.unitCost,
          amount: l.amount,
        }))
      : [blank()],
  );
  const [reserve, setReserve] = useState(edit ? edit.contingency > 0 : true);
  const [rows, setShares] = useState<ShareRow[]>(() =>
    edit?.shares.length ? edit.shares.map((s) => shareRow(s)) : [shareRow()],
  );
  const day = today();
  const overview = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) });
  const bp = settings.organization.contingencyBp;
  const { total } = linesTotal(lines, reserve, bp);
  // A single fund pays for all of it, whatever the lines come to.
  const shares = rows.map((r) =>
    rows.length === 1 && r.fundId ? { ...r, amount: total || null } : r,
  );
  return (
    <FormModal
      title={edit ? "Edit this project" : "Add a project to the plan"}
      submit="Save"
      size="68rem"
      onClose={onClose}
      onSubmit={async () => {
        await api.savePlanItem({
          id: edit?.id ?? null,
          ...v,
          committee,
          lines: lines.map(budgetLine),
          contingency: reserve,
          shares: toShares(shares),
        });
        done("Project saved.");
      }}
    >
      <DetailFields
        value={v}
        set={(part) => setV((o) => ({ ...o, ...part }))}
        beside={
          <Autocomplete
            label="Committee"
            description="Leave blank for other expenses"
            inputWrapperOrder={["label", "input", "description"]}
            data={plan?.committees ?? []}
            value={committee}
            onChange={setCommittee}
          />
        }
      />
      <LineEditor
        lines={lines}
        onChange={setLines}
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
        balances={new Map(overview.data?.funds.map((f) => [f.id, f.cash]))}
      />
    </FormModal>
  );
}

function RemoveModal({ item, onClose }: { item: PlanItem; onClose: () => void }) {
  return (
    <FormModal
      title={`Remove ${item.name}`}
      submit="Remove"
      danger
      onClose={onClose}
      onSubmit={async () => {
        const kept = await api.removePlanItem(item.id);
        done(kept ? "Off the plan. It stays among the projects." : "Project removed.");
      }}
    >
      <Text size="sm">
        It goes off the development plan with its budget lines. If it already has an expense or once
        had a budget, it stays among the projects as one added later.
      </Text>
    </FormModal>
  );
}

function RenameModal({ committee, onClose }: { committee: string; onClose: () => void }) {
  const [name, setName] = useState(committee);
  return (
    <FormModal
      title="Rename this committee"
      submit="Save"
      onClose={onClose}
      onSubmit={async () => {
        await api.renameCommittee(committee, name);
        done("Committee renamed.");
      }}
    >
      <TextField label="Committee" required data-autofocus value={name} onChange={setName} />
    </FormModal>
  );
}

function AdoptModal({ onClose }: { onClose: () => void }) {
  const resolutions = useResolutions();
  const [date, setDate] = useState(today());
  const [resolution, setResolution] = useState<string | null>(null);
  const [warnings, setWarnings] = useState<string[]>([]);
  return (
    <FormModal
      title="Adopt the development plan"
      submit={warnings.length ? "Adopt it anyway" : "Adopt"}
      onClose={onClose}
      onSubmit={async () => {
        const by = resolution ? Number(resolution) : null;
        if (warnings.length === 0) {
          const found = await api.adoptPlan(date, by, false);
          if (found.length) {
            setWarnings(found);
            return false;
          }
        }
        await api.adoptPlan(date, by, true);
        done("The plan is adopted, and its budgets are set.");
      }}
    >
      <Text size="sm">
        Every project gets the budget on the plan. No cash moves. The plan then locks until you
        reopen it.
      </Text>
      <DateField
        label="Adopted on"
        required
        value={date}
        onChange={(v) => {
          setWarnings([]);
          setDate(v);
        }}
      />
      <Select
        label="By resolution"
        description="Needed only if the plan uses a restricted fund"
        inputWrapperOrder={["label", "input", "description"]}
        searchable
        clearable
        data={(resolutions.data ?? []).map((r) => ({
          value: String(r.id),
          label: `No. ${r.number}: ${r.title}`,
        }))}
        value={resolution}
        onChange={(v) => {
          setWarnings([]);
          setResolution(v);
        }}
      />
      {warnings.length > 0 && (
        <Alert color="yellow" title="More is planned than the funds hold">
          {warnings.map((w) => (
            <Text size="sm" key={w}>
              {w}
            </Text>
          ))}
          <Text size="sm" mt="xs">
            This is usual before enrollment. A DV is still refused while its fund is short.
          </Text>
        </Alert>
      )}
    </FormModal>
  );
}

function ReopenModal({ onClose }: { onClose: () => void }) {
  const [date, setDate] = useState(today());
  const [reason, setReason] = useState("");
  return (
    <FormModal
      title="Reopen the development plan"
      submit="Reopen"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.reopenPlan(date, reason);
        done("The plan is open. Adopt it again when it is right.");
      }}
    >
      <Text size="sm">
        The budgets it set are undone until you adopt it again, and its printed copy becomes void.
        Both adoptions stay on record. What was already spent is not touched.
      </Text>
      <TextField
        label="Reason"
        placeholder="Amended at the General Assembly"
        required
        data-autofocus
        value={reason}
        onChange={setReason}
      />
      <DateField label="Date" required value={date} onChange={setDate} />
    </FormModal>
  );
}
