// SPDX-License-Identifier: GPL-3.0-or-later
// Enrollment days, the members, and the fees they pay.

import { Alert, Button, Group, Stack, Table, Tabs, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import type { Go } from "../App";
import { api, type Member, type ReceiptRow, type Session, type SessionDetail } from "../api";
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
  showRow,
  type Tone,
  useAction,
  useClosed,
  useSettings,
} from "../ui";
import { DocumentButtons } from "./Documents";
import {
  CorrectModal,
  EndModal,
  ExportModal,
  StartModal,
  UndoReceiptModal,
  VoidModal,
} from "./EnrollmentForms";
import { Fees } from "./Fees";
import { WriteModal } from "./NotesForms";
import { PaperModal } from "./Papers";
import { type Paid, PaymentDesk } from "./PaymentDesk";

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

/** `receipt` is a number to point out in the session. */
export function Enrollment({
  session,
  receipt,
  go,
}: {
  session: number | undefined;
  receipt: string | undefined;
  go: Go;
}) {
  if (session !== undefined) return <SessionPage id={session} find={receipt} go={go} />;
  return <EnrollmentHome go={go} />;
}

function EnrollmentHome({ go }: { go: Go }) {
  const sessions = useSessions();
  const fees = useFees();
  const settings = useSettings();
  const [starting, setStarting] = useState(false);
  const [tab, setTab] = useState<string | null>("sessions");
  const open = sessions.data?.find((s) => s.state !== "ended");
  const ready = fees.data?.items.some((i) => !i.optional) ?? false;
  const missing = (settings.data?.officers ?? [])
    .filter((o) => o.role !== "associate_treasurer" && !o.fullName.trim())
    .map((o) => o.title);
  return (
    <>
      <PageTitle title="Enrollment">
        {open ? (
          <Button onClick={() => go("enrollment", open.id)}>Open the current session</Button>
        ) : (
          <Button disabled={!ready} onClick={() => setStarting(true)}>
            Start a session
          </Button>
        )}
      </PageTitle>
      {sessions.data?.length === 0 && fees.data && settings.data && tab === "sessions" && (
        <Stack mb="md">
          <Panel title="Before the first session">
            <Ready
              done={ready}
              label="Fees"
              note={
                ready
                  ? "This semester's fees are set."
                  : "Enter the membership fee and the funds it goes to. A session can't start without it."
              }
              action={ready ? "See the fees" : "Set the fees"}
              onClick={() => setTab("fees")}
            />
            <Ready
              done={missing.length === 0}
              label="Officers"
              note={
                missing.length
                  ? `Not named yet: ${missing.join(", ")}. Documents print these names.`
                  : "Every officer is named."
              }
              action={missing.length ? "Add the names" : "See the officers"}
              onClick={() => go("settings", undefined, "officers")}
            />
          </Panel>
        </Stack>
      )}
      <Tabs value={tab} onChange={setTab} keepMounted={false}>
        <Tabs.List mb="md">
          <Tabs.Tab value="sessions">Sessions</Tabs.Tab>
          <Tabs.Tab value="fees">Fees</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="sessions">
          <Loaded query={sessions}>{(rows) => <SessionTable rows={rows} go={go} />}</Loaded>
        </Tabs.Panel>
        <Tabs.Panel value="fees">
          <Loaded query={fees}>{(f) => <Fees schedule={f} />}</Loaded>
        </Tabs.Panel>
      </Tabs>
      {starting && (
        <StartModal
          sessions={sessions.data ?? []}
          onClose={() => setStarting(false)}
          onStarted={(id) => go("enrollment", id)}
        />
      )}
    </>
  );
}

function Ready({
  done,
  label,
  note,
  action,
  onClick,
}: {
  done: boolean;
  label: string;
  note: string;
  action: string;
  onClick: () => void;
}) {
  return (
    <div className="fund">
      <Group justify="space-between" wrap="nowrap">
        <div>
          <Group gap="xs">
            <b>{label}</b>
            <Chip tone={done ? "good" : "warn"}>{done ? "Ready" : "Missing"}</Chip>
          </Group>
          <Text size="sm" c="dimmed">
            {note}
          </Text>
        </div>
        <Button size="xs" variant={done ? "subtle" : "filled"} onClick={onClick}>
          {action}
        </Button>
      </Group>
    </div>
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

type SessionDialog = "end" | "export" | "void" | "note" | "soc" | null;

function SessionPage({ id, find, go }: { id: number; find: string | undefined; go: Go }) {
  const query = useQuery({ queryKey: ["session", id], queryFn: () => api.session(id) });
  const sessions = useSessions();
  const members = useMembers();
  const [dialog, setDialog] = useState<SessionDialog>(null);
  const [fixing, setFixing] = useState<Fixing | null>(null);
  const [last, setLast] = useState<Paid | null>(null);
  const { busy, error, run } = useAction();
  const s = query.data;
  const receipt = s?.receipts.find((r) => r.entryId === fixing?.entry);
  const paid = s?.receipts.find((r) => r.entryId === last?.entry);
  const payer = members.data?.find((m) => m.id === last?.member);
  const twice = s ? usedTwice(s) : [];
  return (
    <>
      <PageTitle
        title="Enrollment"
        prints={
          s?.state === "ended" && (
            <>
              <Button
                variant="default"
                disabled={s.members === 0}
                onClick={() => setDialog("export")}
              >
                Export members
              </Button>
              <Button onClick={() => setDialog("soc")}>Summary of Collection</Button>
            </>
          )
        }
      >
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
                ["Paid in full", s.paidInFull],
                ["Paid in part", s.members - s.paidInFull],
                ["Collected", php(s.collected)],
                [
                  s.countedCash === null ? "Cash that should be in the box" : "Cash expected",
                  php(s.expectedCash),
                ],
                ...(s.countedCash === null
                  ? []
                  : [
                      [
                        s.countedCash < s.expectedCash
                          ? "Counted, short"
                          : s.countedCash > s.expectedCash
                            ? "Counted, over"
                            : "Counted, exact",
                        php(s.countedCash),
                      ] as [string, string],
                    ]),
              ]}
            />
            {s.courses.length > 1 && (
              <Text size="sm" c="dimmed">
                By course:{" "}
                {s.courses
                  .map(
                    (c) =>
                      `${c.course ?? "no course yet"} ${c.full + c.partial} (${c.full} in full, ${c.partial} in part)`,
                  )
                  .join(", ")}
                .
              </Text>
            )}
            {s.state === "running" ? (
              <div className="grid2 desk">
                <Stack gap="md">
                  <PaymentDesk session={s} onPaid={setLast} />
                  {last && paid && live(paid) && (
                    <Panel title="Last payment" pad>
                      <Group justify="space-between">
                        <Text size="sm" aria-live="polite">
                          Receipt <b className="num">{paid.receiptNo}</b>: {paid.payer} paid{" "}
                          {php(paid.amount)}.{" "}
                          {last.balance ? `${php(last.balance)} still owed.` : "Paid in full."}
                        </Text>
                        <Group gap="xs">
                          {last.balance > 0 && payer?.noteId === null && (
                            <Button
                              size="compact-sm"
                              variant="default"
                              onClick={() => setDialog("note")}
                            >
                              Write a promissory note
                            </Button>
                          )}
                          <FixButtons receipt={paid} onFix={setFixing} />
                        </Group>
                      </Group>
                    </Panel>
                  )}
                </Stack>
                <Receipts
                  rows={s.receipts}
                  find={find}
                  shown={6}
                  onFix={setFixing}
                  note={
                    <Button size="compact-sm" variant="subtle" onClick={() => setDialog("void")}>
                      Record a spoiled receipt
                    </Button>
                  }
                />
              </div>
            ) : (
              <Receipts rows={s.receipts} find={find} onFix={setFixing} note="newest first" />
            )}
          </Stack>
        )}
      </Loaded>
      {s && dialog === "end" && <EndModal session={s} onClose={() => setDialog(null)} />}
      {s && dialog === "void" && <VoidModal session={s} onClose={() => setDialog(null)} />}
      {dialog === "note" && last && (
        <WriteModal member={last.member} onClose={() => setDialog(null)} />
      )}
      {s && dialog === "soc" && <SummaryModal session={s} onClose={() => setDialog(null)} />}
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

function SummaryModal({ session: s, onClose }: { session: SessionDetail; onClose: () => void }) {
  // As it was when opened: the new one replaces it while this shows.
  const [old] = useState({ id: s.socDocumentId, number: s.socNumber });
  return (
    <PaperModal
      title={`Summary of Collection, ${s.label}`}
      submit={old.id === null ? "Make the summary" : "Make a new one"}
      what="summary"
      roles={["president"]}
      from={s.date}
      issue={(date, people) => api.issueSoc(s.id, date, people)}
      onClose={onClose}
    >
      <Text size="sm">
        What this session collected, the bills and coins counted, and the cash over or short. The
        collecting officers sign it, and the President notes it.
      </Text>
      {old.id !== null && old.number && (
        <>
          <DocumentButtons id={old.id} number={old.number} what="summary" />
          <Text size="sm" c="dimmed">
            Make a new one only if a receipt was corrected since. It takes the next number, and the
            old one is marked void.
          </Text>
        </>
      )}
    </PaperModal>
  );
}

interface Fixing {
  is: "correct" | "undo";
  entry: number;
}

const live = (r: ReceiptRow) =>
  r.entryId !== null && (r.status === "active" || r.status === "replacement");

/** Receipt numbers that more than one record has. */
export const usedTwice = (s: SessionDetail) => [
  ...new Set(s.receipts.filter((r) => r.duplicate).map((r) => r.receiptNo)),
];

function FixButtons({ receipt: r, onFix }: { receipt: ReceiptRow; onFix: (f: Fixing) => void }) {
  const entry = r.entryId ?? 0;
  if (useClosed()) return null;
  return (
    <Group gap={0} wrap="nowrap" justify="flex-end">
      <Button
        size="compact-xs"
        variant="subtle"
        aria-label={`Correct receipt ${r.receiptNo}`}
        onClick={() => onFix({ is: "correct", entry })}
      >
        Correct
      </Button>
      <Button
        size="compact-xs"
        variant="subtle"
        color="red"
        aria-label={`Undo receipt ${r.receiptNo}`}
        onClick={() => onFix({ is: "undo", entry })}
      >
        Undo
      </Button>
    </Group>
  );
}

function Receipts({
  rows,
  find,
  shown,
  note,
  onFix,
}: {
  rows: ReceiptRow[];
  /** A receipt number to point out. */
  find: string | undefined;
  /** Only this many, until someone asks for the rest. */
  shown?: number;
  note: ReactNode;
  onFix: (f: Fixing) => void;
}) {
  const [all, setAll] = useState(find !== undefined);
  const listed = shown && !all ? rows.slice(0, shown) : rows;
  return (
    <Panel title={shown ? "Latest receipts" : "Receipts"} note={note}>
      <Table>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>No.</Table.Th>
            <Table.Th>Member</Table.Th>
            <Table.Th ta="right">Amount</Table.Th>
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.length === 0 && <Empty columns={3}>No payment yet.</Empty>}
          {listed.map((r, i) => (
            <Table.Tr
              key={r.entryId ?? `void${i}`}
              data-found={r.receiptNo === find}
              ref={r.receiptNo === find ? showRow : undefined}
            >
              <Table.Td className="num">{r.receiptNo}</Table.Td>
              <Table.Td>
                <Group gap={6}>
                  {r.payer}
                  {r.duplicate && <Chip tone="bad">Number used twice</Chip>}
                  {r.status === "reversed" && <Chip>Undone</Chip>}
                  {r.status === "replacement" && <Chip>Corrected</Chip>}
                  {r.pays === "fines" && <Chip>Fines</Chip>}
                  {r.pays === "note" && <Chip>Promissory note</Chip>}
                </Group>
                <Text size="xs" c="dimmed">
                  {showDate(r.date)}
                </Text>
              </Table.Td>
              <Table.Td ta="right" td={r.status === "reversed" ? "line-through" : undefined}>
                {r.entryId !== null && <Money value={r.amount} />}
                {live(r) && r.pays === "fees" && <FixButtons receipt={r} onFix={onFix} />}
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      {shown && rows.length > shown && (
        <Button fullWidth variant="subtle" size="xs" onClick={() => setAll(!all)}>
          {all ? "Show only the latest" : `Show all ${rows.length}`}
        </Button>
      )}
    </Panel>
  );
}

export function standing(m: Member): [string, Tone?] {
  if (!m.paid) return ["Not enrolled"];
  if (m.paid >= (m.charged ?? 0)) return ["Paid in full", "good"];
  return [m.noteId === null ? "Partly paid" : "On a promissory note", "warn"];
}
