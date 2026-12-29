// SPDX-License-Identifier: GPL-3.0-or-later
// Promissory notes: who promised to pay, by when, and what came of it.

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
import { open } from "@tauri-apps/plugin-dialog";
import { useDeferredValue, useState } from "react";
import { api, type Note, type NotesBook } from "../api";
import { php, sum } from "../money";
import {
  CourseFilter,
  Empty,
  Loaded,
  Money,
  PageTitle,
  Panel,
  Stats,
  showDate,
  today,
  useClosed,
  useSorted,
} from "../ui";
import { MEMBER_ORDER, matching } from "./attendance";
import { FIRST_ROWS, FinesReceipts } from "./Fines";
import { UndoPaymentModal } from "./FinesForms";
import { LimitModal, NoteModal, NoteState, useNotes, WriteModal, yearOf } from "./NotesForms";
import { NotesImport } from "./NotesImport";
import { BalancesModal } from "./Papers";
import { noteName, overdue } from "./promises";

/** `open` is a note to show, and `receipt` a number to point out. */
export function Notes({
  open: note,
  receipt,
}: {
  open: number | undefined;
  receipt: string | undefined;
}) {
  const query = useNotes();
  const [file, setFile] = useState<string | null>(null);
  const [dialog, setDialog] = useState<"write" | "print" | null>(null);
  if (file) return <NotesImport path={file} onClose={() => setFile(null)} />;
  return (
    <>
      <PageTitle title="Promissory notes">
        <Button
          variant="default"
          onClick={async () => {
            const path = await open({
              title: "Choose the sheet of old notes",
              filters: [{ name: "Spreadsheet", extensions: ["xlsx", "xlsm", "xls", "ods"] }],
            });
            if (path) setFile(path);
          }}
        >
          Import old notes
        </Button>
        <Button
          variant="default"
          disabled={!query.data?.notes.some((n) => n.status === "open")}
          onClick={() => setDialog("print")}
        >
          Print the list
        </Button>
        <Button onClick={() => setDialog("write")}>Write a note</Button>
      </PageTitle>
      <Loaded query={query}>
        {(book) => <Home book={book} first={note ?? null} find={receipt} />}
      </Loaded>
      {dialog === "write" && <WriteModal onClose={() => setDialog(null)} />}
      {dialog === "print" && <BalancesModal scope="notes" onClose={() => setDialog(null)} />}
    </>
  );
}

function Home({
  book,
  first,
  find,
}: {
  book: NotesBook;
  first: number | null;
  find: string | undefined;
}) {
  const closed = useClosed();
  const day = today();
  const [seeing, setSeeing] = useState(first);
  const [undoing, setUndoing] = useState<number | null>(null);
  const [limiting, setLimiting] = useState(false);
  const unpaid = book.notes.filter((n) => n.status === "open");
  const late = unpaid.filter((n) => overdue(n, day));
  const note = book.notes.find((n) => n.id === seeing);
  const receipt = book.receipts.find((r) => r.entryId === undoing);
  const p = book.policy;
  return (
    <Stack gap="md">
      <Stats
        items={[
          ["Unpaid notes", unpaid.length],
          ["Still owed on notes", php(sum(unpaid.map((n) => n.amount)))],
          ["Overdue", late.length],
          ["Fee notes this semester", p.cap === null ? p.used : `${p.used} of ${p.cap}`],
        ]}
      />
      <Group justify="space-between">
        <Text size="sm" c="dimmed">
          {p.cap === null
            ? "Enter how many members you expect, to set the limit on fee notes."
            : `The limit is ${p.capBp / 100}% of the ${p.expectedMembers} members you expect.`}
        </Text>
        {!closed && (
          <Button size="compact-sm" variant="subtle" onClick={() => setLimiting(true)}>
            {p.cap === null ? "Set the limit" : "Change the limit"}
          </Button>
        )}
      </Group>
      <Tabs defaultValue={find ? "receipts" : "notes"} keepMounted={false}>
        <Tabs.List mb="md">
          <Tabs.Tab value="notes">Notes</Tabs.Tab>
          <Tabs.Tab value="receipts">Receipts</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="notes">
          <List book={book} day={day} onOpen={setSeeing} />
        </Tabs.Panel>
        <Tabs.Panel value="receipts">
          <FinesReceipts
            title="Receipts for notes"
            empty="No note has been paid yet."
            rows={book.receipts}
            find={find}
            onUndo={setUndoing}
          />
        </Tabs.Panel>
      </Tabs>
      {note && (
        <NoteModal note={note} nextReceiptNo={book.nextReceiptNo} onClose={() => setSeeing(null)} />
      )}
      {receipt && (
        <UndoPaymentModal
          receipt={receipt}
          undo={api.undoNote}
          result="Receipt undone. The note is unpaid again."
          onClose={() => setUndoing(null)}
        />
      )}
      {limiting && <LimitModal policy={p} onClose={() => setLimiting(false)} />}
    </Stack>
  );
}

function List({
  book,
  day,
  onOpen,
}: {
  book: NotesBook;
  day: string;
  onOpen: (id: number) => void;
}) {
  const closed = useClosed();
  const [typed, setTyped] = useState("");
  const [which, setWhich] = useState("open");
  const [all, setAll] = useState(false);
  const filter = useDeferredValue(typed);
  const [course, setCourse] = useState("");
  const order = useSorted("notes", {
    ...MEMBER_ORDER,
    due: (n: Note) => n.dueOn,
    amount: (n: Note) => n.amount,
  });
  const rows = order.rows(
    matching(book.notes, filter, (n) => noteName(n)).filter(
      (n) =>
        (which === "all" || (which === "late" ? overdue(n, day) : n.status === "open")) &&
        (!course || n.course === course),
    ),
  );
  const listed = all ? rows : rows.slice(0, FIRST_ROWS);
  return (
    <Stack gap="sm">
      <Group wrap="nowrap">
        <TextInput
          style={{ flex: 1 }}
          placeholder="Find by name, student ID, course, year or note number"
          aria-label="Find notes"
          value={typed}
          onChange={(e) => setTyped(e.currentTarget.value)}
        />
        <CourseFilter value={course} onChange={setCourse} />
        <SegmentedControl
          aria-label="Which notes"
          data={[
            { value: "open", label: "Unpaid" },
            { value: "late", label: "Overdue" },
            { value: "all", label: "All" },
          ]}
          value={which}
          onChange={setWhich}
        />
      </Group>
      <Panel title="Notes" note={`${rows.length} of ${book.notes.length}`}>
        <Table verticalSpacing={6}>
          <Table.Thead>
            <Table.Tr>
              {order.head({ name: "Student", course: "Course", year: "Year" })}
              <Table.Th>Note</Table.Th>
              {order.head({ due: "Promised date" })}
              {order.head({ amount: "Amount" }, { ta: "right" })}
              <Table.Th />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {rows.length === 0 && (
              <Empty columns={5}>
                {book.notes.length ? "No note matches." : "No promissory note yet."}
              </Empty>
            )}
            {listed.map((n) => (
              <Table.Tr key={n.id}>
                <Table.Td>
                  {n.name}
                  <Text size="xs" c="dimmed">
                    {yearOf(n)}
                  </Text>
                </Table.Td>
                <Table.Td>
                  {n.imported ? "Old balance" : n.kind === "fee" ? "Fees" : "Fines"}
                  <Text size="xs" c="dimmed" className="num">
                    {noteName(n)}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Group gap={6}>
                    <span style={{ whiteSpace: "nowrap" }}>{showDate(n.dueOn)}</span>
                    <NoteState note={n} />
                  </Group>
                </Table.Td>
                <Table.Td ta="right">
                  <Money value={n.amount} />
                </Table.Td>
                <Table.Td ta="right">
                  <Button
                    size="compact-xs"
                    variant={n.status === "open" ? "default" : "subtle"}
                    aria-label={`Note of ${n.name}, ${noteName(n)}`}
                    onClick={() => onOpen(n.id)}
                  >
                    {n.status === "open" && !closed ? "Collect" : "See"}
                  </Button>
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
    </Stack>
  );
}
