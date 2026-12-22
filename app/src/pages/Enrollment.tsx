// SPDX-License-Identifier: GPL-3.0-or-later
// Enrollment days, the members, and the fees they pay.

import { Alert, Button, Group, Stack, Table, Tabs, Text, TextInput } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type Member, type Session } from "../api";
import { php } from "../money";
import {
  Chip,
  Empty,
  Loaded,
  Money,
  PageTitle,
  Panel,
  Problem,
  Stats,
  showDate,
  type Tone,
  useAction,
} from "../ui";
import {
  CollectModal,
  CorrectModal,
  EndModal,
  ExportModal,
  MemberModal,
  StartModal,
  UndoReceiptModal,
  VoidModal,
} from "./EnrollmentForms";
import { Fees } from "./Fees";

export const useMembers = () => useQuery({ queryKey: ["members"], queryFn: api.members });
export const useSessions = () => useQuery({ queryKey: ["sessions"], queryFn: api.sessions });
export const useFees = () => useQuery({ queryKey: ["fees"], queryFn: api.feeSchedule });

export const YEARS: Record<string, string> = {
  "1": "1st year",
  "2": "2nd year",
  "3": "3rd year",
  "4": "4th year",
  irregular: "Irregular",
};

const STATES: Record<Session["state"], [string, Tone?]> = {
  running: ["Running", "good"],
  paused: ["Paused", "warn"],
  ended: ["Ended"],
};

const State = ({ state }: { state: Session["state"] }) => (
  <Chip tone={STATES[state][1]}>{STATES[state][0]}</Chip>
);

export function Enrollment({
  session,
  find,
  go,
}: {
  session: number | undefined;
  find: string | undefined;
  go: Go;
}) {
  if (session !== undefined) return <SessionPage id={session} go={go} />;
  return <EnrollmentHome find={find} go={go} />;
}

function EnrollmentHome({ find, go }: { find: string | undefined; go: Go }) {
  const sessions = useSessions();
  const fees = useFees();
  const [dialog, setDialog] = useState<"start" | "export" | null>(null);
  const [tab, setTab] = useState<string | null>(find ? "members" : "sessions");
  const open = sessions.data?.find((s) => s.state !== "ended");
  const ready = fees.data?.items.some((i) => !i.optional);
  return (
    <>
      <PageTitle title="Enrollment">
        <Button
          variant="default"
          disabled={!sessions.data?.some((s) => s.members > 0)}
          onClick={() => setDialog("export")}
        >
          Export members
        </Button>
        {open ? (
          <Button onClick={() => go("enrollment", open.id)}>Open the current session</Button>
        ) : (
          <Button disabled={!ready} onClick={() => setDialog("start")}>
            Start a session
          </Button>
        )}
      </PageTitle>
      {fees.data && !ready && tab !== "fees" && (
        <Alert mb="md" title="Set the fees first">
          <Stack gap="xs" align="flex-start">
            <Text size="sm">
              Enter this semester's membership fee and the funds it goes to. Then the first
              enrollment session can start.
            </Text>
            <Button size="xs" onClick={() => setTab("fees")}>
              Set the fees
            </Button>
          </Stack>
        </Alert>
      )}
      <Tabs value={tab} onChange={setTab} keepMounted={false}>
        <Tabs.List mb="md">
          <Tabs.Tab value="sessions">Sessions</Tabs.Tab>
          <Tabs.Tab value="members">Members</Tabs.Tab>
          <Tabs.Tab value="fees">Fees</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="sessions">
          <Loaded query={sessions}>{(rows) => <SessionTable rows={rows} go={go} />}</Loaded>
        </Tabs.Panel>
        <Tabs.Panel value="members">
          <Members find={find ?? ""} />
        </Tabs.Panel>
        <Tabs.Panel value="fees">
          <Loaded query={fees}>{(f) => <Fees schedule={f} />}</Loaded>
        </Tabs.Panel>
      </Tabs>
      {dialog === "start" && (
        <StartModal
          sessions={sessions.data ?? []}
          onClose={() => setDialog(null)}
          onStarted={(id) => go("enrollment", id)}
        />
      )}
      {dialog === "export" && (
        <ExportModal
          sessions={sessions.data ?? []}
          session={null}
          onClose={() => setDialog(null)}
        />
      )}
    </>
  );
}

function SessionTable({ rows, go }: { rows: Session[]; go: Go }) {
  return (
    <Table highlightOnHover>
      <Table.Thead>
        <Table.Tr>
          <Table.Th>Session</Table.Th>
          <Table.Th>Date</Table.Th>
          <Table.Th>State</Table.Th>
          <Table.Th ta="right">Members</Table.Th>
          <Table.Th ta="right">Collected</Table.Th>
          <Table.Th ta="right">Cash over or short</Table.Th>
          <Table.Th />
        </Table.Tr>
      </Table.Thead>
      <Table.Tbody>
        {rows.length === 0 && <Empty columns={7}>No enrollment session yet.</Empty>}
        {rows.map((s) => (
          <Table.Tr key={s.id}>
            <Table.Td>{s.label}</Table.Td>
            <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(s.date)}</Table.Td>
            <Table.Td>
              <State state={s.state} />
            </Table.Td>
            <Table.Td ta="right" className="num">
              {s.members}
            </Table.Td>
            <Table.Td ta="right">
              <Money value={s.collected} />
            </Table.Td>
            <Table.Td ta="right">
              {s.countedCash !== null && <Money value={s.countedCash - s.expectedCash} />}
            </Table.Td>
            <Table.Td ta="right">
              <Button
                size="compact-sm"
                variant="subtle"
                aria-label={`Open ${s.label}, ${showDate(s.date)}`}
                onClick={() => go("enrollment", s.id)}
              >
                Open
              </Button>
            </Table.Td>
          </Table.Tr>
        ))}
      </Table.Tbody>
    </Table>
  );
}

type SessionDialog = "collect" | "end" | "export" | "void" | null;

function SessionPage({ id, go }: { id: number; go: Go }) {
  const query = useQuery({ queryKey: ["session", id], queryFn: () => api.session(id) });
  const sessions = useSessions();
  const [dialog, setDialog] = useState<SessionDialog>(null);
  const [fixing, setFixing] = useState<{ is: "correct" | "undo"; entry: number } | null>(null);
  const { busy, error, run } = useAction();
  const s = query.data;
  const receipt = s?.receipts.find((r) => r.entryId === fixing?.entry);
  const twice = [
    ...new Set((s?.receipts ?? []).filter((r) => r.duplicate).map((r) => r.receiptNo)),
  ];
  return (
    <>
      <PageTitle title="Enrollment">
        {s?.state === "running" && (
          <>
            <Button
              variant="default"
              disabled={busy}
              onClick={() => run(() => api.pauseSession(id))}
            >
              Pause
            </Button>
            <Button variant="default" onClick={() => setDialog("end")}>
              End session
            </Button>
            <Button onClick={() => setDialog("collect")}>Record a payment</Button>
          </>
        )}
        {s?.state === "paused" && (
          <>
            <Button variant="default" onClick={() => setDialog("end")}>
              End session
            </Button>
            <Button loading={busy} onClick={() => run(() => api.resumeSession(id))}>
              Resume
            </Button>
          </>
        )}
        {s?.state === "ended" && (
          <Button disabled={s.members === 0} onClick={() => setDialog("export")}>
            Export members
          </Button>
        )}
      </PageTitle>
      <Loaded query={query}>
        {(s) => (
          <Stack gap="md">
            <Group justify="space-between">
              <Group gap="sm">
                <Text component="h2" fz={26} m={0} ff="var(--serif)" fw={400}>
                  {s.label}
                </Text>
                <State state={s.state} />
              </Group>
              <Button variant="subtle" size="compact-sm" onClick={() => go("enrollment")}>
                All sessions
              </Button>
            </Group>
            <Text size="sm" c="dimmed">
              {showDate(s.date)}. Collecting: {s.collectors.join(", ")}. Starting cash{" "}
              {php(s.openingCash)}.
            </Text>
            <Problem text={error} />
            {s.state === "paused" && (
              <Alert color="yellow">Paused. Resume it to record payments again.</Alert>
            )}
            {s.gaps.length > 0 && (
              <Alert color="yellow" title="Skipped receipt numbers">
                <Text size="sm">
                  {s.gaps.join(", ")}. Look for these pages in the booklet. Record the payment, or
                  mark the page as spoiled.
                </Text>
              </Alert>
            )}
            {twice.length > 0 && (
              <Alert color="red" title="Receipt numbers used twice">
                <Text size="sm">{twice.join(", ")}. Correct the one that was typed wrong.</Text>
              </Alert>
            )}
            <Stats
              items={[
                ["Members enrolled", s.members],
                ["Collected", php(s.collected)],
                [
                  s.countedCash === null ? "Cash that should be in the box" : "Cash expected",
                  php(s.expectedCash),
                ],
                s.countedCash === null
                  ? ["Next receipt", s.nextReceiptNo ?? "Type it"]
                  : [
                      s.countedCash < s.expectedCash
                        ? "Counted, short"
                        : s.countedCash > s.expectedCash
                          ? "Counted, over"
                          : "Counted, exact",
                      php(s.countedCash),
                    ],
              ]}
            />
            <Panel
              title="Receipts"
              note={
                s.state === "running" ? (
                  <Button size="compact-sm" variant="subtle" onClick={() => setDialog("void")}>
                    Record a spoiled receipt
                  </Button>
                ) : (
                  "newest first"
                )
              }
            >
              <Table>
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>No.</Table.Th>
                    <Table.Th>Date</Table.Th>
                    <Table.Th>Member</Table.Th>
                    <Table.Th ta="right">Amount</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {s.receipts.length === 0 && <Empty columns={5}>No payment yet.</Empty>}
                  {s.receipts.map((r, i) => {
                    const live = r.status === "active" || r.status === "replacement";
                    return (
                      <Table.Tr key={r.entryId ?? `void${i}`}>
                        <Table.Td className="num">{r.receiptNo}</Table.Td>
                        <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(r.date)}</Table.Td>
                        <Table.Td>
                          <Group gap="xs">
                            {r.payer}
                            {r.duplicate && <Chip tone="bad">Number used twice</Chip>}
                            {r.status === "reversed" && <Chip>Undone</Chip>}
                            {r.status === "replacement" && <Chip>Corrected</Chip>}
                          </Group>
                        </Table.Td>
                        <Table.Td
                          ta="right"
                          td={r.status === "reversed" ? "line-through" : undefined}
                        >
                          {r.entryId !== null && <Money value={r.amount} />}
                        </Table.Td>
                        <Table.Td ta="right" style={{ whiteSpace: "nowrap" }}>
                          {live && r.entryId !== null && (
                            <>
                              <Button
                                size="compact-xs"
                                variant="subtle"
                                aria-label={`Correct receipt ${r.receiptNo}`}
                                onClick={() => setFixing({ is: "correct", entry: r.entryId ?? 0 })}
                              >
                                Correct
                              </Button>
                              <Button
                                size="compact-xs"
                                variant="subtle"
                                color="red"
                                aria-label={`Undo receipt ${r.receiptNo}`}
                                onClick={() => setFixing({ is: "undo", entry: r.entryId ?? 0 })}
                              >
                                Undo
                              </Button>
                            </>
                          )}
                        </Table.Td>
                      </Table.Tr>
                    );
                  })}
                </Table.Tbody>
              </Table>
            </Panel>
          </Stack>
        )}
      </Loaded>
      {s && dialog === "collect" && <CollectModal session={s} onClose={() => setDialog(null)} />}
      {s && dialog === "end" && <EndModal session={s} onClose={() => setDialog(null)} />}
      {s && dialog === "void" && <VoidModal session={s} onClose={() => setDialog(null)} />}
      {dialog === "export" && (
        <ExportModal sessions={sessions.data ?? []} session={id} onClose={() => setDialog(null)} />
      )}
      {receipt && fixing?.is === "correct" && (
        <CorrectModal
          entry={fixing.entry}
          receipt={receipt}
          collectors={s?.collectors ?? []}
          onClose={() => setFixing(null)}
        />
      )}
      {receipt && fixing?.is === "undo" && (
        <UndoReceiptModal
          entry={fixing.entry}
          receipt={receipt}
          collectors={s?.collectors ?? []}
          onClose={() => setFixing(null)}
        />
      )}
    </>
  );
}

export function standing(m: Member): [string, Tone?] {
  if (!m.paid) return ["Not enrolled"];
  return m.paid >= (m.charged ?? 0) ? ["Paid in full", "good"] : ["Partly paid", "warn"];
}

function Members({ find }: { find: string }) {
  const members = useMembers();
  const [filter, setFilter] = useState(find);
  const [editing, setEditing] = useState<Member | "new" | null>(null);
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (m: Member) => {
    const text = [m.name, m.studentId, YEARS[m.yearLevel ?? ""], m.track, standing(m)[0]]
      .join(" ")
      .toLowerCase();
    return words.every((w) => text.includes(w));
  };
  return (
    <Stack gap="sm">
      <Group>
        <TextInput
          style={{ flex: 1 }}
          placeholder="Find by name, student ID, year or status"
          aria-label="Find members"
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
        />
        <Button variant="default" onClick={() => setEditing("new")}>
          Add a member
        </Button>
      </Group>
      <Loaded query={members}>
        {(all) => {
          const rows = all.filter(matches);
          return (
            <Panel title="Members" note={`${rows.length} of ${all.length}`}>
              <Table>
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Student ID</Table.Th>
                    <Table.Th>Name</Table.Th>
                    <Table.Th>Year</Table.Th>
                    <Table.Th>Track</Table.Th>
                    <Table.Th>Status</Table.Th>
                    <Table.Th ta="right">Still owed</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {rows.length === 0 && (
                    <Empty columns={7}>
                      {all.length ? "No member matches." : "No member yet."}
                    </Empty>
                  )}
                  {rows.map((m) => {
                    const [label, tone] = standing(m);
                    return (
                      <Table.Tr key={m.id}>
                        <Table.Td className="num">{m.studentId}</Table.Td>
                        <Table.Td>{m.name}</Table.Td>
                        <Table.Td>{YEARS[m.yearLevel ?? ""]}</Table.Td>
                        <Table.Td>{m.track}</Table.Td>
                        <Table.Td>
                          <Chip tone={tone}>{label}</Chip>
                        </Table.Td>
                        <Table.Td ta="right">
                          {m.paid ? <Money value={(m.charged ?? 0) - m.paid} /> : null}
                        </Table.Td>
                        <Table.Td ta="right">
                          <Button
                            size="compact-xs"
                            variant="subtle"
                            aria-label={`Edit ${m.name}`}
                            onClick={() => setEditing(m)}
                          >
                            Edit
                          </Button>
                        </Table.Td>
                      </Table.Tr>
                    );
                  })}
                </Table.Tbody>
              </Table>
            </Panel>
          );
        }}
      </Loaded>
      {editing && (
        <MemberModal
          edit={editing === "new" ? null : editing}
          year="1"
          onClose={() => setEditing(null)}
        />
      )}
    </Stack>
  );
}
