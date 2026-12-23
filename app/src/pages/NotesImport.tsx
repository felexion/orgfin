// SPDX-License-Identifier: GPL-3.0-or-later
// A look at a sheet of old promissory notes before any is recorded.

import { Button, Group, SegmentedControl, Select, Stack, Table, Text } from "@mantine/core";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type NoteField, type NotesLayout, type NotesPreview } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  done,
  Empty,
  Loaded,
  message,
  PageTitle,
  Panel,
  Problem,
  Stats,
  showDate,
  type Tone,
  useAction,
} from "../ui";
import { useMembers } from "./Enrollment";
import { FIRST_ROWS } from "./Fines";

const GUESS: NotesLayout = { sheet: null, fields: {}, chosen: false };
const NEW = "new";

const FIELDS: [NoteField, string][] = [
  ["name", "Name, or last name"],
  ["firstName", "First name, if apart"],
  ["studentId", "Student ID"],
  ["year", "Year and course"],
  ["reference", "Note number"],
  ["issued", "Date of the note"],
  ["due", "Promised date"],
  ["balance", "Unpaid balance"],
  ["fee", "Enrollment fee"],
  ["shirt", "Department shirt"],
  ["fines", "Fines"],
  ["totalPaid", "Total paid"],
  ["paidOn", "Date paid"],
];

const STATES: Record<"paid" | "known" | "unreadable", [string, Tone?]> = {
  paid: ["Already paid", "good"],
  known: ["Already in OrgFin"],
  unreadable: ["Can't be read", "bad"],
};

export function NotesImport({ path, onClose }: { path: string; onClose: () => void }) {
  const [layout, setLayout] = useState(GUESS);
  const query = useQuery({
    queryKey: ["notes file", path, layout],
    queryFn: () => api.previewNotes(path, layout),
    placeholderData: keepPreviousData,
    gcTime: 0,
  });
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
        />
      )}
    </Loaded>
  );
}

function Review({
  path,
  preview: p,
  problem,
  onLayout,
  onClose,
}: {
  path: string;
  preview: NotesPreview;
  problem: string | null;
  onLayout: (l: NotesLayout) => void;
  onClose: () => void;
}) {
  const members = useMembers();
  /** Who a row is, chosen by hand. Null leaves the row out. */
  const [picks, setPicks] = useState<Record<number, string | null>>({});
  const [show, setShow] = useState("ready");
  const [all, setAll] = useState(false);
  const { busy, error, run } = useAction();
  const who = (r: NotesPreview["rows"][number]) => {
    const pick = picks[r.row];
    return pick === undefined ? (r.memberId === null ? null : String(r.memberId)) : pick;
  };
  const ready = p.rows.filter((r) => r.state === "ready");
  const taken = ready.filter((r) => who(r) !== null);
  const strangers = ready.filter((r) => who(r) === null);
  const rows = show === "all" ? p.rows : ready;
  const listed = all ? rows : rows.slice(0, FIRST_ROWS);
  const people = [
    { value: NEW, label: "Add as a new member" },
    ...(members.data ?? []).map((m) => ({
      value: String(m.id),
      label: [m.name, m.studentId].filter(Boolean).join(", "),
    })),
  ];
  return (
    <>
      <PageTitle title="Import old notes">
        <Button variant="default" disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button
          loading={busy}
          disabled={taken.length === 0}
          onClick={async () => {
            const ok = await run(async () => {
              const r = await api.importNotes(path, {
                hash: p.hash,
                layout: p.layout,
                rows: taken.map((x) => [x.row, who(x) === NEW ? null : Number(who(x))]),
              });
              done(
                `${r.notes} notes imported, ${php(r.total)} in all. ${r.newMembers} members added.`,
              );
            });
            if (ok) onClose();
          }}
        >
          Import {taken.length} notes
        </Button>
      </PageTitle>
      <Stack gap="md">
        <Text size="sm" c="dimmed">
          {path.split(/[\\/]/).pop()}. Nothing is recorded until you click Import. Notes that are
          already paid are left out, and no money moves until someone pays.
        </Text>
        <Problem text={error ?? problem} />
        <Stats
          items={[
            ["Notes in the file", p.rows.length],
            ["Still unpaid", ready.length],
            ["To import", taken.length],
            ["Amount to import", php(sum(taken.map((r) => r.amount)))],
          ]}
        />
        <Panel title="Where things are" pad>
          <div className="columns">
            <Select
              label="Tab"
              allowDeselect={false}
              data={p.sheets}
              value={p.layout.sheet}
              onChange={(sheet) => onLayout({ ...GUESS, sheet })}
            />
            {FIELDS.map(([key, label]) => {
              const at = p.layout.fields[key] ?? null;
              return (
                <Select
                  key={key}
                  label={label}
                  placeholder="None"
                  clearable
                  data={p.columns.map((c) => ({ value: String(c.index), label: c.label }))}
                  value={at === null ? null : String(at)}
                  onChange={(v) => {
                    setPicks({});
                    onLayout({
                      ...p.layout,
                      fields: { ...p.layout.fields, [key]: v === null ? null : Number(v) },
                      chosen: true,
                    });
                  }}
                />
              );
            })}
          </div>
        </Panel>
        {strangers.length > 0 && (
          <Group justify="space-between">
            <Text size="sm">
              {strangers.length} unpaid {strangers.length === 1 ? "note has" : "notes have"} no
              member yet. Choose who each one is, or add them. The same name is added once.
            </Text>
            <Button
              size="xs"
              variant="default"
              onClick={() =>
                setPicks((o) => ({
                  ...o,
                  ...Object.fromEntries(strangers.map((r) => [r.row, NEW])),
                }))
              }
            >
              Add them all as new members
            </Button>
          </Group>
        )}
        <Panel
          title="Notes"
          note={
            <SegmentedControl
              size="xs"
              aria-label="Which rows"
              data={[
                { value: "ready", label: `Unpaid (${ready.length})` },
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
                <Table.Th w={60}>Row</Table.Th>
                <Table.Th>In the file</Table.Th>
                <Table.Th>Member</Table.Th>
                <Table.Th>Promised date</Table.Th>
                <Table.Th ta="right">Unpaid</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {rows.length === 0 && (
                <Empty columns={5}>
                  No unpaid note was found. Check the tab and the columns above.
                </Empty>
              )}
              {listed.map((r) => (
                <Table.Tr key={r.row}>
                  <Table.Td className="num">{r.row}</Table.Td>
                  <Table.Td>
                    {r.name || "No name"}
                    <Text size="xs" c="dimmed">
                      {[r.studentId, r.year, r.reference].filter(Boolean).join(", ")}
                    </Text>
                    {r.notes.map((t) => (
                      <Text size="xs" c="var(--warn)" key={t}>
                        {t}
                      </Text>
                    ))}
                  </Table.Td>
                  <Table.Td>
                    {r.state === "ready" ? (
                      <Group gap="xs" wrap="nowrap">
                        <Select
                          aria-label={`Member for row ${r.row}`}
                          placeholder="Left out. Choose a member"
                          style={{ flex: 1 }}
                          searchable
                          clearable
                          limit={20}
                          data={people}
                          value={who(r)}
                          onChange={(v) => setPicks((o) => ({ ...o, [r.row]: v }))}
                        />
                        {r.matchedBy === "name" && picks[r.row] === undefined && (
                          <Chip tone="warn">By name</Chip>
                        )}
                      </Group>
                    ) : (
                      <Chip tone={STATES[r.state][1]}>{STATES[r.state][0]}</Chip>
                    )}
                  </Table.Td>
                  <Table.Td style={{ whiteSpace: "nowrap" }}>{showDate(r.dueOn)}</Table.Td>
                  <Table.Td ta="right">
                    <span className="num">{php(r.amount)}</span>
                    <Text size="xs" c="dimmed">
                      {[
                        r.fee && `fee ${php(r.fee)}`,
                        r.shirt && `shirt ${php(r.shirt)}`,
                        r.fines && `fines ${php(r.fines)}`,
                      ]
                        .filter(Boolean)
                        .join(", ")}
                    </Text>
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
