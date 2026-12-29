// SPDX-License-Identifier: GPL-3.0-or-later
// Events and fines, laid out like the paper sheet: IN and OUT under each
// event, one student per row, and a total.

import {
  Button,
  Group,
  SegmentedControl,
  Stack,
  Table,
  Tabs,
  Text,
  TextInput,
} from "@mantine/core";
import { useViewportSize } from "@mantine/hooks";
import { useQuery } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { Fragment, useDeferredValue, useState } from "react";
import {
  api,
  type FineEvent,
  type FineMark,
  type FinesRow,
  type FinesSheet,
  type ReceiptRow,
} from "../api";
import { php, sum } from "../money";
import {
  Chip,
  CourseFilter,
  Empty,
  Loaded,
  Money,
  PageTitle,
  Panel,
  Stats,
  showDate,
  showRow,
  useClosed,
  useSorted,
} from "../ui";
import { cell, MEMBER_ORDER, matching, windowOf } from "./attendance";
import { Attendance } from "./FinesAttendance";
import { EventModal, MemberFinesModal, UndoPaymentModal } from "./FinesForms";
import { FinesImport } from "./FinesImport";
import { WriteModal, yearOf } from "./NotesForms";

export const useFines = () => useQuery({ queryKey: ["fines"], queryFn: api.fines });

/** Rows drawn before someone asks for the rest. */
export const FIRST_ROWS = 100;

/** `open` is an event to show, and `receipt` a number to point out. */
export function Fines({
  open: first,
  receipt,
}: {
  open: number | undefined;
  receipt: string | undefined;
}) {
  const query = useFines();
  const [event, setEvent] = useState<number | null>(first ?? null);
  const [file, setFile] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const recording = query.data?.events.find((e) => e.id === event);
  if (file) return <FinesImport path={file} onClose={() => setFile(null)} />;
  if (query.data && recording)
    return (
      <Attendance
        key={recording.id}
        event={recording}
        rows={query.data.rows}
        onClose={() => setEvent(null)}
      />
    );
  return (
    <>
      <PageTitle title="Events and fines">
        <Button
          variant="default"
          onClick={async () => {
            const path = await open({
              title: "Choose the fines sheet",
              filters: [{ name: "Spreadsheet", extensions: ["xlsx", "xlsm", "xls", "ods"] }],
            });
            if (path) setFile(path);
          }}
        >
          Import from Excel
        </Button>
        <Button onClick={() => setAdding(true)}>Add an event</Button>
      </PageTitle>
      <Loaded query={query}>
        {(sheet) => <Home sheet={sheet} find={receipt} onEvent={setEvent} />}
      </Loaded>
      {adding && (
        <EventModal edit={null} onClose={() => setAdding(false)} onSaved={(id) => setEvent(id)} />
      )}
    </>
  );
}

function Home({
  sheet,
  find,
  onEvent,
}: {
  sheet: FinesSheet;
  find: string | undefined;
  onEvent: (id: number) => void;
}) {
  const [member, setMember] = useState<number | null>(null);
  const [debtor, setDebtor] = useState<number | null>(null);
  const [undoing, setUndoing] = useState<number | null>(null);
  const [promise, setPromise] = useState<{ member: number; fines: number[] } | null>(null);
  const charged = sum(sheet.rows.map((r) => r.charged));
  const paid = sum(sheet.rows.map((r) => r.paid));
  const row = sheet.rows.find((r) => r.memberId === member);
  const old = sheet.earlier.rows.find((r) => r.memberId === debtor);
  const receipt = sheet.receipts.find((r) => r.entryId === undoing);
  return (
    <Stack gap="md">
      <Stats
        items={[
          ["Fines", php(charged)],
          ["Collected", php(paid)],
          ["Still owed", php(charged - paid)],
          ["Students who owe", sheet.rows.filter((r) => r.charged > r.paid).length],
        ]}
      />
      <Tabs defaultValue={find ? "receipts" : "sheet"} keepMounted={false}>
        <Tabs.List mb="md">
          <Tabs.Tab value="sheet">Sheet</Tabs.Tab>
          {sheet.earlier.rows.length > 0 && (
            <Tabs.Tab value="earlier">Earlier semesters ({sheet.earlier.rows.length})</Tabs.Tab>
          )}
          <Tabs.Tab value="receipts">Receipts</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="sheet">
          {sheet.events.length === 0 ? (
            <Panel title="No event yet" pad>
              <Text size="sm">
                Add an event, then record who signed in and out. Each miss is a fine. If you already
                keep a fines sheet in Excel, import it instead.
              </Text>
            </Panel>
          ) : (
            <Sheet sheet={sheet} onEvent={onEvent} onMember={setMember} />
          )}
        </Tabs.Panel>
        <Tabs.Panel value="earlier">
          <Earlier sheet={sheet} onMember={setDebtor} />
        </Tabs.Panel>
        <Tabs.Panel value="receipts">
          <FinesReceipts
            title="Receipts for fines"
            empty="No fine has been paid yet."
            rows={sheet.receipts}
            find={find}
            onUndo={setUndoing}
          />
        </Tabs.Panel>
      </Tabs>
      {row && (
        <MemberFinesModal
          row={row}
          events={sheet.events}
          nextReceiptNo={sheet.nextReceiptNo}
          onNote={(fines) => {
            setPromise({ member: row.memberId, fines });
            setMember(null);
          }}
          onClose={() => setMember(null)}
        />
      )}
      {old && (
        <MemberFinesModal
          row={old}
          events={sheet.earlier.events}
          nextReceiptNo={sheet.nextReceiptNo}
          onNote={(fines) => {
            setPromise({ member: old.memberId, fines });
            setDebtor(null);
          }}
          onClose={() => setDebtor(null)}
        />
      )}
      {promise && <WriteModal {...promise} onClose={() => setPromise(null)} />}
      {receipt && (
        <UndoPaymentModal
          receipt={receipt}
          undo={api.undoFines}
          result="Receipt undone. The fines are owed again."
          onClose={() => setUndoing(null)}
        />
      )}
    </Stack>
  );
}

/** Fines that closed semesters left unpaid. What is collected goes to this semester's Fines Fund. */
function Earlier({ sheet, onMember }: { sheet: FinesSheet; onMember: (id: number) => void }) {
  const { events, rows } = sheet.earlier;
  return (
    <Panel
      title="Still owed from earlier semesters"
      note={php(sum(rows.map((r) => r.charged - r.paid)))}
    >
      <Table>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Student</Table.Th>
            <Table.Th>Events</Table.Th>
            <Table.Th ta="right">Still owed</Table.Th>
            <Table.Th />
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.length === 0 && <Empty columns={4}>Nothing is left from earlier semesters.</Empty>}
          {rows.map((r) => (
            <Table.Tr key={r.memberId}>
              <Table.Td>
                {r.name}
                <Text size="xs" c="dimmed">
                  {yearOf(r)}
                </Text>
              </Table.Td>
              <Table.Td>
                {r.marks.map((m) => (
                  <Text size="sm" key={m.fineId}>
                    {events.find((e) => e.id === m.eventId)?.name}
                  </Text>
                ))}
              </Table.Td>
              <Table.Td ta="right">
                <Money value={r.charged - r.paid} fw={600} />
              </Table.Td>
              <Table.Td ta="right">
                <Button
                  size="compact-xs"
                  variant="default"
                  aria-label={`Earlier fines of ${r.name}`}
                  onClick={() => onMember(r.memberId)}
                >
                  Collect
                </Button>
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
    </Panel>
  );
}

function Sheet({
  sheet,
  onEvent,
  onMember,
}: {
  sheet: FinesSheet;
  onEvent: (id: number) => void;
  onMember: (id: number) => void;
}) {
  const closed = useClosed();
  const { width } = useViewportSize();
  const [typed, setTyped] = useState("");
  const [who, setWho] = useState("all");
  const [all, setAll] = useState(false);
  // How many events back from the newest. The table never scrolls sideways.
  const [back, setBack] = useState(0);
  const filter = useDeferredValue(typed);
  const fit = width > 0 && width < 1180 ? 2 : 4;
  const { from, to } = windowOf(sheet.events.length, fit, back);
  const events = sheet.events.slice(from, to);
  const [course, setCourse] = useState("");
  const order = useSorted("fines", {
    ...MEMBER_ORDER,
    total: (r: FinesRow) => r.charged,
    owed: (r: FinesRow) => r.charged - r.paid,
  });
  const rows = order.rows(
    matching(sheet.rows, filter).filter(
      (r) => (who === "all" || r.charged > r.paid) && (!course || r.course === course),
    ),
  );
  const listed = all ? rows : rows.slice(0, FIRST_ROWS);
  return (
    <Stack gap="sm">
      <Group wrap="nowrap">
        <TextInput
          style={{ flex: 1 }}
          placeholder="Find by name, student ID, course or year"
          aria-label="Find students"
          value={typed}
          onChange={(e) => setTyped(e.currentTarget.value)}
        />
        <CourseFilter value={course} onChange={setCourse} />
        <SegmentedControl
          aria-label="Which students"
          data={[
            { value: "all", label: "Everyone" },
            { value: "owing", label: "Still owes" },
          ]}
          value={who}
          onChange={setWho}
        />
      </Group>
      <Panel
        title={`${rows.length} of ${sheet.rows.length} students`}
        note={
          sheet.events.length > fit ? (
            <Group gap="xs">
              <Button
                size="compact-sm"
                variant="default"
                disabled={from === 0}
                onClick={() => setBack(back + fit)}
              >
                Earlier events
              </Button>
              <Text size="sm" className="num">
                {from + 1} to {to} of {sheet.events.length}
              </Text>
              <Button
                size="compact-sm"
                variant="default"
                disabled={back === 0}
                onClick={() => setBack(Math.max(0, back - fit))}
              >
                Later events
              </Button>
            </Group>
          ) : closed ? (
            "choose an event to see attendance"
          ) : (
            "choose an event to record attendance"
          )
        }
      >
        <Table className="fines" layout="fixed" verticalSpacing={6} horizontalSpacing={8}>
          <colgroup>
            <col />
            {events.map((e) => (
              <Fragment key={e.id}>
                <col style={{ width: 56 }} />
                <col style={{ width: 56 }} />
              </Fragment>
            ))}
            <col style={{ width: 98 }} />
            <col style={{ width: 98 }} />
            <col style={{ width: 92 }} />
          </colgroup>
          <Table.Thead>
            <Table.Tr>
              {order.head(
                { name: "Student", id: "ID", course: "Course", year: "Year" },
                { rowSpan: 2 },
              )}
              {events.map((e) => (
                <Table.Th key={e.id} colSpan={2} className="event">
                  <button type="button" className="link" onClick={() => onEvent(e.id)}>
                    {e.name}
                  </button>
                  <small>{showDate(e.date)}</small>
                </Table.Th>
              ))}
              {order.head({ total: "Total" }, { rowSpan: 2, ta: "right" })}
              {order.head({ owed: "Still owed" }, { rowSpan: 2, ta: "right" })}
              <Table.Th rowSpan={2} />
            </Table.Tr>
            <Table.Tr>
              {events.flatMap((e) => [
                <Table.Th key={`${e.id}in`} className="event">
                  IN
                </Table.Th>,
                <Table.Th key={`${e.id}out`} className="out">
                  OUT
                </Table.Th>,
              ])}
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {rows.length === 0 && (
              <Empty columns={events.length * 2 + 4}>
                {sheet.rows.length
                  ? "No student matches."
                  : "Add members on the Members page first."}
              </Empty>
            )}
            {listed.map((r) => (
              <Table.Tr key={r.memberId}>
                <Table.Td>
                  {r.name}
                  <Text size="xs" c="dimmed">
                    {yearOf(r)}
                  </Text>
                </Table.Td>
                {events.flatMap((e) => cells(e, r))}
                <Table.Td ta="right">
                  <Money value={r.charged} />
                </Table.Td>
                <Table.Td ta="right">
                  {r.charged > r.paid ? <Money value={r.charged - r.paid} fw={600} /> : null}
                </Table.Td>
                <Table.Td ta="right">
                  {r.marks.some((m) => m.amount > 0 || m.waivedReason) && (
                    <Button
                      size="compact-xs"
                      variant={collectable(r) ? "default" : "subtle"}
                      aria-label={`Fines of ${r.name}`}
                      onClick={() => onMember(r.memberId)}
                    >
                      {collectable(r) && !closed ? "Collect" : "See"}
                    </Button>
                  )}
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
        {rows.length > FIRST_ROWS && (
          <Button fullWidth variant="subtle" size="xs" onClick={() => setAll(!all)}>
            {all ? `Show only the first ${FIRST_ROWS}` : `Show all ${rows.length}`}
          </Button>
        )}
      </Panel>
      <Text size="xs" c="dimmed">
        0 means present, and a blank cell means nothing is recorded, which adds no fine. A crossed
        out fine is waived, a green one is paid, and an orange one is on a promissory note.
      </Text>
    </Stack>
  );
}

/** Has a fine that is neither paid nor promised. */
const collectable = (r: FinesRow) => r.marks.some((m) => m.amount > m.paid && m.note === null);

function cells(e: FineEvent, r: FinesRow) {
  const m = r.marks.find((x) => x.eventId === e.id);
  return [
    <Table.Td key={`${e.id}in`} className="num event">
      <Shown missed={m?.missedIn ?? null} event={e} mark={m} />
    </Table.Td>,
    <Table.Td key={`${e.id}out`} className="num out">
      <Shown missed={m?.missedOut ?? null} event={e} mark={m} />
    </Table.Td>,
  ];
}

function Shown({
  missed,
  event,
  mark,
}: {
  missed: boolean | null;
  event: FineEvent;
  mark: FineMark | undefined;
}) {
  const text = cell(missed, event.rate);
  if (!missed)
    return (
      <Text span inherit c="dimmed">
        {text}
      </Text>
    );
  if (mark?.waivedReason)
    return (
      <Text span inherit c="dimmed" td="line-through" title={`Waived: ${mark.waivedReason}`}>
        {text}
      </Text>
    );
  const [tone, title] =
    mark && mark.paid >= mark.amount
      ? ["good", "Paid"]
      : mark?.note
        ? ["warn", "On a promissory note"]
        : ["bad", ""];
  return (
    <Text span inherit fw={600} c={`var(--${tone})`} title={title}>
      {text}
    </Text>
  );
}

/** Receipts that can be undone, for fines and for notes. */
export function FinesReceipts({
  title,
  empty,
  rows,
  find,
  onUndo,
}: {
  title: string;
  empty: string;
  rows: ReceiptRow[];
  /** A receipt number to point out. */
  find: string | undefined;
  onUndo: (entry: number) => void;
}) {
  const closed = useClosed();
  return (
    <Panel title={title} note="newest first">
      <Table>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>No.</Table.Th>
            <Table.Th>Date</Table.Th>
            <Table.Th>Student</Table.Th>
            <Table.Th ta="right">Amount</Table.Th>
            <Table.Th />
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.length === 0 && <Empty columns={5}>{empty}</Empty>}
          {rows.map((r) => (
            <Table.Tr
              key={r.entryId}
              data-found={r.receiptNo === find}
              ref={r.receiptNo === find ? showRow : undefined}
            >
              <Table.Td className="num">{r.receiptNo}</Table.Td>
              <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(r.date)}</Table.Td>
              <Table.Td>
                <Group gap={6}>
                  {r.payer}
                  {r.duplicate && <Chip tone="bad">Number used twice</Chip>}
                  {r.status === "reversed" && <Chip>Undone</Chip>}
                </Group>
              </Table.Td>
              <Table.Td ta="right" td={r.status === "reversed" ? "line-through" : undefined}>
                <Money value={r.amount} />
              </Table.Td>
              <Table.Td ta="right">
                {r.status !== "reversed" && !closed && (
                  <Button
                    size="compact-xs"
                    variant="subtle"
                    color="red"
                    aria-label={`Undo receipt ${r.receiptNo}`}
                    onClick={() => r.entryId !== null && onUndo(r.entryId)}
                  >
                    Undo
                  </Button>
                )}
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
    </Panel>
  );
}
