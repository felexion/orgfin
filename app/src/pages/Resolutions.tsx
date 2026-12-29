// SPDX-License-Identifier: GPL-3.0-or-later
import {
  Alert,
  Anchor,
  Button,
  Group,
  List,
  Modal,
  MultiSelect,
  SegmentedControl,
  Select,
  Stack,
  Table,
  Tabs,
  Text,
  Textarea,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import type { Go } from "../App";
import {
  type AllocationInput,
  type AllocationRow,
  api,
  type JournalEntry,
  type Project,
  type Resolution,
  type ResolutionInput,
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
  MoneyField,
  nextKey,
  PageTitle,
  Problem,
  showDate,
  TextField,
  today,
  useAction,
  useClosed,
  useSettings,
  useSorted,
} from "../ui";
import { Files } from "./Files";
import { FundTransfer } from "./FundTransfer";

type Dialog =
  | { is: "resolution"; edit: Resolution | null }
  | { is: "allocate" }
  | { is: "undo"; row: AllocationRow }
  | { is: "see"; id: number };

const KINDS: Record<string, string> = {
  dev_plan: "Development plan adopted",
  allocate: "Budget set",
  reallocate: "Budget returned",
  closeout: "Leftover returned on closing",
  petty_cash: "Petty cash",
  reversal: "Undone entry",
};

export const useProjects = () => useQuery({ queryKey: ["projects"], queryFn: api.projects });
export const useResolutions = () =>
  useQuery({ queryKey: ["resolutions"], queryFn: api.resolutions });

/** `open` is a resolution to show. */
export function Resolutions({ open, go }: { open: number | undefined; go: Go }) {
  const resolutions = useResolutions();
  const projects = useProjects();
  const allocations = useQuery({ queryKey: ["allocations"], queryFn: api.allocations });
  const journal = useQuery({ queryKey: ["journal"], queryFn: api.journal });
  const settings = useSettings();
  const [dialog, setDialog] = useState<Dialog | null>(
    open === undefined ? null : { is: "see", id: open },
  );
  const order = useSorted("resolutions", {
    number: (r: Resolution) => r.number,
    title: (r) => r.title,
    date: (r) => r.adoptedOn,
  });
  const close = () => setDialog(null);
  const seeing = dialog?.is === "see" && resolutions.data?.find((r) => r.id === dialog.id);
  const fundName = (id: number) => settings.data?.funds.find((f) => f.id === id)?.name;
  return (
    <>
      <PageTitle title="Resolutions">
        <FundTransfer />
        <Button variant="default" onClick={() => setDialog({ is: "resolution", edit: null })}>
          Add a resolution
        </Button>
        <Button
          disabled={!projects.data?.length || !resolutions.data?.length}
          onClick={() => setDialog({ is: "allocate" })}
        >
          Set a budget
        </Button>
      </PageTitle>
      <Text size="sm" c="dimmed" mb="md">
        A budget sets aside money for a project from one or more funds, by a resolution. No cash
        moves until an expense is released. Projects are added on the{" "}
        <Anchor component="button" size="sm" onClick={() => go("projects")}>
          Projects
        </Anchor>{" "}
        page, and an adopted development plan sets their budgets by itself.
      </Text>
      <Tabs defaultValue="resolutions" keepMounted={false}>
        <Tabs.List mb="sm">
          <Tabs.Tab value="resolutions">Resolutions</Tabs.Tab>
          <Tabs.Tab value="budgets">Budget entries</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="resolutions">
          <Loaded query={resolutions}>
            {(rows) => (
              <Table verticalSpacing="sm">
                <Table.Thead>
                  <Table.Tr>
                    {order.head({ number: "No." })}
                    {order.head({ title: "Title" })}
                    {order.head({ date: "Adopted" })}
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {rows.length === 0 && <Empty columns={4}>No resolutions yet.</Empty>}
                  {order.rows(rows).map((r) => (
                    <Table.Tr key={r.id}>
                      <Table.Td>{r.number}</Table.Td>
                      <Table.Td>
                        <Anchor
                          component="button"
                          ta="left"
                          size="sm"
                          onClick={() => setDialog({ is: "see", id: r.id })}
                        >
                          {r.title}
                        </Anchor>
                        {r.sponsorName && (
                          <Text size="sm" c="dimmed">
                            Sponsored by {r.sponsorName}
                            {r.sponsorPosition && `, ${r.sponsorPosition}`}
                          </Text>
                        )}
                        {r.authorizedFunds.map((id) => (
                          <Chip key={id}>Authorizes {fundName(id)}</Chip>
                        ))}
                      </Table.Td>
                      <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(r.adoptedOn)}</Table.Td>
                      <Table.Td ta="right" style={{ whiteSpace: "nowrap" }}>
                        {r.inUse ? (
                          <Text size="xs" c="dimmed" span>
                            In use, locked
                          </Text>
                        ) : (
                          <Button
                            size="compact-xs"
                            variant="subtle"
                            onClick={() => setDialog({ is: "resolution", edit: r })}
                          >
                            Edit
                          </Button>
                        )}
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            )}
          </Loaded>
        </Tabs.Panel>
        <Tabs.Panel value="budgets">
          <Loaded query={allocations}>
            {(rows) => (
              <Table verticalSpacing="sm">
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Date</Table.Th>
                    <Table.Th>Entry</Table.Th>
                    <Table.Th>Project and fund</Table.Th>
                    <Table.Th ta="right">Amount</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {rows.length === 0 && <Empty columns={5}>No budgets yet.</Empty>}
                  {rows.map((a) => (
                    <BudgetRow
                      key={a.id}
                      row={a}
                      onUndo={() => setDialog({ is: "undo", row: a })}
                    />
                  ))}
                </Table.Tbody>
              </Table>
            )}
          </Loaded>
        </Tabs.Panel>
      </Tabs>
      {dialog?.is === "resolution" && settings.data && (
        <ResolutionModal edit={dialog.edit} settings={settings.data} onClose={close} />
      )}
      {dialog?.is === "allocate" && settings.data && projects.data && resolutions.data && (
        <AllocateModal
          settings={settings.data}
          projects={projects.data}
          resolutions={resolutions.data}
          onClose={close}
        />
      )}
      {seeing && (
        <SeeModal
          resolution={seeing}
          funds={seeing.authorizedFunds.map(fundName).filter((f) => f !== undefined)}
          budgets={(allocations.data ?? []).filter((a) => a.resolution === seeing.number)}
          transfers={(journal.data ?? []).filter(
            (e) => e.kind === "fund_transfer" && e.resolution === seeing.number,
          )}
          go={go}
          onClose={close}
        />
      )}
      {dialog?.is === "undo" && <UndoModal row={dialog.row} onClose={close} />}
    </>
  );
}

/** One resolution: what it says, the budgets and expense under it, its files. */
function SeeModal({
  resolution: r,
  funds,
  budgets,
  transfers,
  go,
  onClose,
}: {
  resolution: Resolution;
  funds: string[];
  budgets: AllocationRow[];
  transfers: JournalEntry[];
  go: Go;
  onClose: () => void;
}) {
  const expense = r.expenseId;
  return (
    <Modal
      opened
      onClose={onClose}
      size="lg"
      title={<Text fw={600}>Resolution No. {r.number}</Text>}
    >
      <Stack gap="sm">
        <Text>{r.title}</Text>
        <Text size="sm" c="dimmed">
          Adopted {showDate(r.adoptedOn)}
          {r.sponsorName && `, sponsored by ${r.sponsorName}`}
          {r.sponsorPosition && `, ${r.sponsorPosition}`}.
          {funds.length > 0 && ` Authorizes ${funds.join(", ")}.`}
        </Text>
        {r.notes && <Text size="sm">{r.notes}</Text>}
        {budgets.length > 0 && (
          <div className="bill">
            {budgets.flatMap((a) =>
              a.lines.map((l) => (
                <div className="row" key={`${a.id}|${l.project}|${l.fund}`}>
                  <div>
                    {l.project}, {l.fund}
                    <Text size="xs" c="dimmed">
                      {KINDS[a.kind] ?? a.kind}, {showDate(a.date)}
                      {a.reversed && ", undone"}
                    </Text>
                  </div>
                  <Money value={l.amount} />
                </div>
              )),
            )}
          </div>
        )}
        {transfers.length > 0 && (
          <div className="bill">
            {transfers.flatMap((e) =>
              e.lines.map((l) => (
                <div className="row" key={`${e.id}|${l.fund}`}>
                  <div>
                    {l.fund}
                    <Text size="xs" c="dimmed">
                      Moved between funds, {showDate(e.date)}
                      {e.reversedBy && ", undone"}
                    </Text>
                  </div>
                  <Money value={l.amount} />
                </div>
              )),
            )}
          </div>
        )}
        {expense !== null && (
          <Group>
            <Button size="xs" variant="default" onClick={() => go("expenses", expense)}>
              Open its expense
            </Button>
          </Group>
        )}
        <Text size="sm" fw={600}>
          Files
        </Text>
        <Files target={{ resolution: r.id }} />
        <AuditPacket resolution={r} />
      </Stack>
    </Modal>
  );
}

/** Everything about the resolution in one PDF, for the Auditor. */
function AuditPacket({ resolution: r }: { resolution: Resolution }) {
  const packet = useQuery({ queryKey: ["packet", r.id], queryFn: () => api.packet(r.id) });
  const { busy, error, run } = useAction();
  async function saveAs() {
    const path = await save({
      defaultPath: `Audit packet, Resolution No. ${r.number.replace(/[<>:"/\\|?*]/g, "-")}.pdf`,
      filters: [{ name: "PDF", extensions: ["pdf"] }],
    });
    if (!path) return;
    await api.exportPacket(r.id, today(), path);
    done("Audit packet saved.");
  }
  return (
    <>
      <Text size="sm" fw={600}>
        Audit packet
      </Text>
      <Loaded query={packet}>
        {({ parts, missing, notes }) => (
          <Stack gap="xs">
            <Text size="sm" c="dimmed">
              One PDF for the Auditor, with every paper and file of this resolution in order.
            </Text>
            {parts.length > 0 && (
              <List type="ordered" size="sm">
                {parts.map((p) => (
                  <List.Item key={`${p.what} ${p.name}`}>
                    {p.what}: <span className="num">{p.name}</span>
                  </List.Item>
                ))}
              </List>
            )}
            {missing.length > 0 && (
              <Alert color="yellow" title="Not in the packet yet">
                {missing.map((m) => (
                  <Text size="sm" key={m}>
                    {m}
                  </Text>
                ))}
              </Alert>
            )}
            {notes.map((n) => (
              <Text size="sm" key={n}>
                {n}
              </Text>
            ))}
            <Group gap="xs">
              <Button
                size="xs"
                variant="default"
                loading={busy}
                onClick={() => run(() => api.viewPacket(r.id, today()))}
              >
                Open the packet
              </Button>
              <Button size="xs" variant="default" disabled={busy} onClick={() => run(saveAs)}>
                Save it as a file
              </Button>
            </Group>
          </Stack>
        )}
      </Loaded>
      <Problem text={error} />
    </>
  );
}

function BudgetRow({ row: a, onUndo }: { row: AllocationRow; onUndo: () => void }) {
  const closed = useClosed();
  return (
    <Table.Tr style={{ verticalAlign: "top" }}>
      <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(a.date)}</Table.Td>
      <Table.Td>
        {KINDS[a.kind] ?? a.kind} {a.reversed && <Chip>Undone</Chip>}
        {a.resolution && <Text size="sm">Resolution No. {a.resolution}</Text>}
        {a.memo && (
          <Text size="sm" c="dimmed">
            {a.memo}
          </Text>
        )}
      </Table.Td>
      <Table.Td>
        {a.lines.map((l) => (
          <Text size="sm" key={`${l.project}|${l.fund}`}>
            {l.project}, {l.fund}
          </Text>
        ))}
      </Table.Td>
      <Table.Td ta="right">
        {a.lines.map((l) => (
          <Text size="sm" key={`${l.project}|${l.fund}`}>
            <Money value={l.amount} />
          </Text>
        ))}
      </Table.Td>
      <Table.Td ta="right">
        {!closed &&
          !a.reversed &&
          a.kind !== "reversal" &&
          a.kind !== "closeout" &&
          a.kind !== "dev_plan" && (
            <Button size="compact-xs" variant="subtle" color="red" onClick={onUndo}>
              Undo
            </Button>
          )}
      </Table.Td>
    </Table.Tr>
  );
}

function ResolutionModal({
  edit,
  settings,
  onClose,
}: {
  edit: Resolution | null;
  settings: Settings;
  onClose: () => void;
}) {
  const [v, setV] = useState<ResolutionInput>({
    id: edit?.id ?? null,
    number: edit?.number ?? "",
    title: edit?.title ?? "",
    adoptedOn: edit?.adoptedOn ?? today(),
    sponsorName: edit?.sponsorName ?? "",
    sponsorPosition: edit?.sponsorPosition ?? "",
    notes: edit?.notes ?? "",
    authorizedFunds: edit?.authorizedFunds ?? [],
  });
  const set = (part: Partial<ResolutionInput>) => setV((o) => ({ ...o, ...part }));
  const restricted = settings.funds.filter((f) => f.restricted);
  return (
    <FormModal
      title={edit ? `Resolution No. ${edit.number}` : "Add a resolution"}
      submit="Save"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        await api.saveResolution(v);
        done("Resolution saved.");
      }}
    >
      <Group align="flex-start">
        <TextField
          label="Number"
          placeholder="12"
          required
          data-autofocus
          w={110}
          value={v.number}
          onChange={(number) => set({ number })}
        />
        <DateField
          label="Adopted on"
          required
          value={v.adoptedOn}
          onChange={(adoptedOn) => set({ adoptedOn })}
        />
      </Group>
      <TextField label="Title" required value={v.title} onChange={(title) => set({ title })} />
      <Group grow>
        <TextField
          label="Sponsor"
          value={v.sponsorName ?? ""}
          onChange={(sponsorName) => set({ sponsorName })}
        />
        <TextField
          label="Sponsor's position"
          value={v.sponsorPosition ?? ""}
          onChange={(sponsorPosition) => set({ sponsorPosition })}
        />
      </Group>
      {restricted.length > 0 && (
        <MultiSelect
          label="Restricted funds it authorizes using"
          description="Choose one only if the resolution itself says so."
          data={restricted.map((f) => ({ value: String(f.id), label: f.name }))}
          value={v.authorizedFunds.map(String)}
          onChange={(ids) => set({ authorizedFunds: ids.map(Number) })}
        />
      )}
      <Textarea
        label="Notes"
        value={v.notes ?? ""}
        onChange={(e) => set({ notes: e.currentTarget.value })}
      />
    </FormModal>
  );
}

interface Line {
  key: number;
  project: string | null;
  fund: string | null;
  amount: number | null;
}

const line = (project: string | null = null): Line => ({
  key: nextKey(),
  project,
  fund: null,
  amount: null,
});

function AllocateModal({
  settings,
  projects,
  resolutions,
  onClose,
}: {
  settings: Settings;
  projects: Project[];
  resolutions: Resolution[];
  onClose: () => void;
}) {
  const [kind, setKind] = useState<AllocationInput["kind"]>("allocate");
  const [resolution, setResolution] = useState<string | null>(null);
  const [date, setDate] = useState(today());
  const [memo, setMemo] = useState("");
  const [lines, setLines] = useState<Line[]>(() => [line()]);
  const [warnings, setWarnings] = useState<string[]>([]);
  // Any edit makes earlier warnings stale, so it has to be checked again.
  const edit = (f: () => void) => {
    setWarnings([]);
    f();
  };
  const change = (key: number, part: Partial<Line>) =>
    edit(() => setLines((o) => o.map((l) => (l.key === key ? { ...l, ...part } : l))));
  const giving = kind === "allocate";
  return (
    <FormModal
      title={giving ? "Set a budget" : "Return a budget"}
      submit={warnings.length ? "Record it anyway" : "Record"}
      size="xl"
      onClose={onClose}
      onSubmit={async () => {
        if (!resolution) throw new Error("Choose the resolution.");
        const input: AllocationInput = {
          kind,
          date,
          resolutionId: Number(resolution),
          memo,
          lines: lines.map((l) => {
            if (!l.project || !l.fund || !l.amount)
              throw new Error("Each line needs a project, a fund and an amount.");
            return { projectId: Number(l.project), fundId: Number(l.fund), amount: l.amount };
          }),
        };
        if (warnings.length === 0) {
          const found = await api.allocate(input, false);
          if (found.length) {
            setWarnings(found);
            return false;
          }
        }
        await api.allocate(input, true);
        done(giving ? "Budget set." : "Budget returned.");
      }}
    >
      <SegmentedControl
        data={[
          { value: "allocate", label: "Set money aside for a project" },
          { value: "reallocate", label: "Return a project's money to its fund" },
        ]}
        value={kind}
        onChange={(v) => edit(() => setKind(v as AllocationInput["kind"]))}
      />
      <Group grow align="flex-start">
        <Select
          label="By resolution"
          required
          searchable
          data={resolutions.map((r) => ({
            value: String(r.id),
            label: `No. ${r.number}: ${r.title}`,
          }))}
          value={resolution}
          onChange={(v) => edit(() => setResolution(v))}
        />
        <DateField label="Date" required value={date} onChange={(v) => edit(() => setDate(v))} />
      </Group>
      <Stack gap={6}>
        {lines.map((l, i) => {
          const left = projects
            .find((p) => String(p.id) === l.project)
            ?.funds.find((f) => String(f.fundId) === l.fund)?.remaining;
          return (
            <Group key={l.key} gap="xs" align="flex-start" wrap="nowrap">
              <Select
                aria-label={`Project ${i + 1}`}
                placeholder="Project"
                searchable
                style={{ flex: 1 }}
                data={projects.map((p) => ({ value: String(p.id), label: p.name }))}
                value={l.project}
                onChange={(project) => change(l.key, { project })}
              />
              <Select
                aria-label={`Fund ${i + 1}`}
                placeholder="Fund"
                searchable
                style={{ flex: 1 }}
                data={settings.funds.map((f) => ({ value: String(f.id), label: f.name }))}
                value={l.fund}
                onChange={(fund) => change(l.key, { fund })}
                description={giving || left === undefined ? undefined : `Has ${php(left)} left`}
                inputWrapperOrder={["input", "description"]}
              />
              <MoneyField
                aria-label={`Amount ${i + 1}`}
                w={150}
                value={l.amount}
                onChange={(amount) => change(l.key, { amount })}
              />
              <Button
                variant="subtle"
                color="gray"
                size="compact-sm"
                mt={6}
                disabled={lines.length === 1}
                aria-label={`Remove line ${i + 1}`}
                onClick={() => edit(() => setLines((o) => o.filter((x) => x.key !== l.key)))}
              >
                Remove
              </Button>
            </Group>
          );
        })}
        <Group justify="space-between">
          <Button
            variant="light"
            size="xs"
            onClick={() => edit(() => setLines((o) => [...o, line(o.at(-1)?.project)]))}
          >
            Add a line
          </Button>
          <Text size="sm">Total {php(sum(lines.map((l) => l.amount)))}</Text>
        </Group>
      </Stack>
      <TextField label="Memo" value={memo} onChange={(v) => edit(() => setMemo(v))} />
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

function UndoModal({ row, onClose }: { row: AllocationRow; onClose: () => void }) {
  const [date, setDate] = useState(today());
  const [reason, setReason] = useState("");
  return (
    <FormModal
      title="Undo this budget entry"
      submit="Undo"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.reverseAllocation(row.id, date, reason);
        done("The budget entry was undone.");
      }}
    >
      <Text size="sm">
        The entry stays on record, and an opposite entry cancels it. Use this for typing mistakes.
        If a new resolution returns the money, record that instead.
      </Text>
      <TextField label="Reason" required data-autofocus value={reason} onChange={setReason} />
      <DateField label="Date" required value={date} onChange={setDate} />
    </FormModal>
  );
}
