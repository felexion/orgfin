// SPDX-License-Identifier: GPL-3.0-or-later
// A look at an Excel fines sheet before anything is recorded.

import {
  Alert,
  Button,
  Checkbox,
  Group,
  List,
  SegmentedControl,
  Select,
  Stack,
  Table,
  Text,
} from "@mantine/core";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type FinesLayout, type FinesPreview } from "../api";
import { php } from "../money";
import {
  Chip,
  DateField,
  done,
  Empty,
  Loaded,
  message,
  PageTitle,
  Panel,
  Problem,
  Stats,
  showDate,
  TextField,
  useAction,
} from "../ui";
import { useMembers } from "./Enrollment";
import { FIRST_ROWS } from "./Fines";

const GUESS: FinesLayout = {
  sheet: null,
  idColumn: null,
  nameColumn: null,
  firstNameColumn: null,
  courseColumn: null,
  chosen: false,
};

export function FinesImport({ path, onClose }: { path: string; onClose: () => void }) {
  const [layout, setLayout] = useState(GUESS);
  const query = useQuery({
    queryKey: ["fines file", path, layout],
    queryFn: () => api.previewFines(path, layout),
    placeholderData: keepPreviousData,
    gcTime: 0,
  });
  const [kept, setKept] = useState<string[] | null>(null);
  if (kept)
    return (
      <>
        <PageTitle title="Import fines">
          <Button onClick={onClose}>See the sheet</Button>
        </PageTitle>
        <Alert color="yellow" title={`${kept.length} left as they were`}>
          <Text size="sm">The rest was imported. These differ from the file, so check them:</Text>
          <List size="sm">
            {kept.map((k) => (
              <List.Item key={k}>{k}</List.Item>
            ))}
          </List>
        </Alert>
      </>
    );
  // A new file or tab starts with fresh choices.
  return (
    <Loaded query={query}>
      {(p) => (
        <Review
          key={`${p.hash} ${p.layout.sheet}`}
          path={path}
          preview={p}
          problem={query.error ? message(query.error) : null}
          onLayout={setLayout}
          onClose={onClose}
          onKept={setKept}
        />
      )}
    </Loaded>
  );
}

interface EventEdit {
  take: boolean;
  name: string;
  date: string;
}

function Review({
  path,
  preview: p,
  problem,
  onLayout,
  onClose,
  onKept,
}: {
  path: string;
  preview: FinesPreview;
  problem: string | null;
  onLayout: (l: FinesLayout) => void;
  onClose: () => void;
  onKept: (kept: string[]) => void;
}) {
  const members = useMembers();
  const [edits, setEdits] = useState<Record<number, Partial<EventEdit>>>({});
  /** The member chosen for a row by hand. Null leaves the row out. */
  const [picks, setPicks] = useState<Record<number, number | null>>({});
  const [show, setShow] = useState("check");
  const [all, setAll] = useState(false);
  const { busy, error, run } = useAction();

  const events = p.events.map((e) => ({
    ...e,
    ...{ take: true, date: e.existingDate ?? "" },
    ...edits[e.column],
    known: e.existingDate !== null && (edits[e.column]?.name ?? e.name) === e.name,
  }));
  const change = (column: number, part: Partial<EventEdit>) =>
    setEdits((o) => ({ ...o, [column]: { ...o[column], ...part } }));
  const memberOf = (r: FinesPreview["rows"][number]) =>
    picks[r.row] === undefined ? r.memberId : (picks[r.row] ?? null);
  const matched = p.rows.filter((r) => memberOf(r) !== null);
  const check = p.rows.filter(
    (r) =>
      r.memberId === null ||
      r.matchedBy === "name" ||
      r.problems.length > 0 ||
      r.changes.length > 0,
  );
  const rows = show === "all" ? p.rows : check;
  const listed = all ? rows : rows.slice(0, FIRST_ROWS);
  const columns = p.columns.map((c) => ({ value: String(c.index), label: c.label }));
  const column = (key: Exclude<keyof FinesLayout, "sheet" | "chosen">, label: string) => (
    <Select
      label={label}
      placeholder="None"
      clearable
      data={columns}
      value={p.layout[key] === null ? null : String(p.layout[key])}
      onChange={(v) => {
        setPicks({});
        onLayout({ ...p.layout, [key]: v === null ? null : Number(v), chosen: true });
      }}
    />
  );
  const people = (members.data ?? []).map((m) => ({
    value: String(m.id),
    label: [m.name, m.studentId].filter(Boolean).join(", "),
  }));
  return (
    <>
      <PageTitle title="Import fines">
        <Button variant="default" disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button
          loading={busy}
          disabled={matched.length === 0 || !events.some((e) => e.take)}
          onClick={async () => {
            let kept: string[] = [];
            const ok = await run(async () => {
              const taken = events.filter((e) => e.take);
              const undated = taken.find((e) => !e.date);
              if (undated) throw new Error(`Enter the date of ${undated.name || "each event"}.`);
              const result = await api.importFines(path, {
                hash: p.hash,
                layout: p.layout,
                events: taken.map(({ column, name, date }) => ({ column, name, date })),
                rows: matched.map((r) => [r.row, memberOf(r) ?? 0]),
              });
              kept = result.kept;
              done(
                `Imported. ${result.written} attendance records were written.${
                  result.courses ? ` ${result.courses} members got their course.` : ""
                }`,
              );
            });
            if (!ok) return;
            if (kept.length) onKept(kept);
            else onClose();
          }}
        >
          Import {matched.length} students
        </Button>
      </PageTitle>
      <Stack gap="md">
        <Text size="sm" c="dimmed">
          {path.split(/[\\/]/).pop()}. Nothing is recorded until you click Import. Blank cells are
          never fines, and they erase nothing that is already recorded.
        </Text>
        <Problem text={error ?? problem} />
        <Stats
          items={[
            ["Students in the file", p.rows.length],
            ["Matched to a member", matched.length],
            ["Left out", p.rows.length - matched.length],
          ]}
        />
        <Panel title="Where the students are" pad>
          <Group grow align="flex-start">
            <Select
              label="Tab"
              allowDeselect={false}
              data={p.sheets}
              value={p.layout.sheet}
              onChange={(sheet) => onLayout({ ...GUESS, sheet })}
            />
            {column("idColumn", "Student ID")}
            {column("nameColumn", "Name, or last name")}
            {column("firstNameColumn", "First name, if apart")}
            {column("courseColumn", "Course, if there")}
          </Group>
        </Panel>
        <Panel title="Events" note={`${events.filter((e) => e.take).length} chosen`}>
          <Table>
            <Table.Thead>
              <Table.Tr>
                <Table.Th w={40} />
                <Table.Th>Event</Table.Th>
                <Table.Th w={190}>Date</Table.Th>
                <Table.Th ta="right">Fine</Table.Th>
                <Table.Th ta="right">Recorded</Table.Th>
                <Table.Th ta="right">Misses</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {events.map((e) => (
                <Table.Tr key={e.column}>
                  <Table.Td>
                    <Checkbox
                      aria-label={`Import ${e.name}`}
                      checked={e.take}
                      onChange={(x) => change(e.column, { take: x.currentTarget.checked })}
                    />
                  </Table.Td>
                  <Table.Td>
                    <TextField
                      aria-label="Event name"
                      disabled={!e.take}
                      value={e.name}
                      onChange={(name) => change(e.column, { name })}
                    />
                  </Table.Td>
                  <Table.Td>
                    {e.known ? (
                      <Text size="sm">{showDate(e.existingDate)}, already in OrgFin</Text>
                    ) : (
                      <DateField
                        aria-label={`Date of ${e.name}`}
                        disabled={!e.take}
                        value={e.date}
                        onChange={(date) => change(e.column, { date })}
                      />
                    )}
                  </Table.Td>
                  <Table.Td ta="right" className="num">
                    {php(e.rate)}
                  </Table.Td>
                  <Table.Td ta="right" className="num">
                    {e.recorded}
                  </Table.Td>
                  <Table.Td ta="right" className="num">
                    {e.misses}
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Panel>
        <Panel
          title="Students"
          note={
            <SegmentedControl
              size="xs"
              aria-label="Which rows"
              data={[
                { value: "check", label: `To check (${check.length})` },
                { value: "all", label: `All (${p.rows.length})` },
              ]}
              value={show}
              onChange={setShow}
            />
          }
        >
          <Table verticalSpacing={6}>
            <Table.Thead>
              <Table.Tr>
                <Table.Th w={70}>Row</Table.Th>
                <Table.Th>In the file</Table.Th>
                <Table.Th>Member</Table.Th>
                <Table.Th ta="right">Fines</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {rows.length === 0 && (
                <Empty columns={4}>Every row matches a member by student ID.</Empty>
              )}
              {listed.map((r) => (
                <Table.Tr key={r.row}>
                  <Table.Td className="num">{r.row}</Table.Td>
                  <Table.Td>
                    {r.name || "No name"}
                    <Text size="xs" c="dimmed">
                      {r.studentId}
                    </Text>
                    {[...r.problems, ...r.changes].map((t) => (
                      <Text size="xs" c="var(--warn)" key={t}>
                        {t}
                      </Text>
                    ))}
                  </Table.Td>
                  <Table.Td>
                    {r.matchedBy === "id" ? (
                      people.find((m) => m.value === String(r.memberId))?.label
                    ) : (
                      <Group gap="xs" wrap="nowrap">
                        <Select
                          aria-label={`Member for row ${r.row}`}
                          placeholder="Left out. Choose a member"
                          style={{ flex: 1 }}
                          searchable
                          clearable
                          limit={20}
                          data={people}
                          value={memberOf(r) === null ? null : String(memberOf(r))}
                          onChange={(v) =>
                            setPicks((o) => ({ ...o, [r.row]: v === null ? null : Number(v) }))
                          }
                        />
                        {r.matchedBy === "name" && picks[r.row] === undefined && (
                          <Chip tone="warn">By name</Chip>
                        )}
                      </Group>
                    )}
                  </Table.Td>
                  <Table.Td ta="right" className="num">
                    {php(r.total)}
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
    </>
  );
}
