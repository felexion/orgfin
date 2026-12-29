// SPDX-License-Identifier: GPL-3.0-or-later
// Everyone on record, and whether they have paid.

import { Alert, Button, Checkbox, Group, Select, Table, Text, TextInput } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type Member } from "../api";
import {
  Chip,
  CourseFilter,
  done,
  Empty,
  Loaded,
  Money,
  PageTitle,
  Panel,
  Problem,
  useAction,
  useClosed,
  useSettings,
  useSorted,
} from "../ui";
import { MEMBER_ORDER } from "./attendance";
import { standing, useMembers, useSessions, YEARS } from "./Enrollment";
import { ExportModal, MemberModal } from "./EnrollmentForms";
import { MemberDataModal } from "./MemberData";

const owed = (m: Member) => (m.paid ? (m.charged ?? 0) - m.paid : null);

export function Members({ find, go }: { find: string; go: Go }) {
  const members = useMembers();
  const sessions = useSessions();
  const courses = useSettings().data?.courses;
  const old = useQuery({ queryKey: ["old tracks"], queryFn: api.oldTracks }).data ?? [];
  const [dialog, setDialog] = useState<"export" | "add" | null>(null);
  const [filter, setFilter] = useState(find);
  const [course, setCourse] = useState("");
  const [editing, setEditing] = useState<Member | null>(null);
  const [data, setData] = useState<Member | null>(null);
  /** The members to set a course for. Null when not choosing. */
  const [picked, setPicked] = useState<Set<number> | null>(null);
  const order = useSorted("members", {
    ...MEMBER_ORDER,
    status: (m: Member) => standing(m)[0],
    owed,
  });
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (m: Member) => {
    const text = [m.name, m.studentId, YEARS[m.yearLevel ?? ""], m.course ?? "no course"]
      .concat(m.track ?? m.oldTrack ?? "", standing(m)[0])
      .join(" ")
      .toLowerCase();
    return (!course || m.course === course) && words.every((w) => text.includes(w));
  };
  const closed = useClosed();
  const typed = old.reduce((n, o) => n + o.members, 0);
  return (
    <>
      <PageTitle
        title="Members"
        prints={
          <Button
            variant="default"
            disabled={!sessions.data?.some((s) => s.members > 0)}
            onClick={() => setDialog("export")}
          >
            Export members
          </Button>
        }
      >
        {!!courses?.some((c) => !c.retired) && !!members.data?.length && (
          <Button variant="default" onClick={() => setPicked(picked ? null : new Set())}>
            {picked ? "Stop choosing" : "Set the course of many"}
          </Button>
        )}
        <Button onClick={() => setDialog("add")}>Add a member</Button>
      </PageTitle>
      {!closed && courses?.length === 0 && !!members.data?.length && (
        <Alert mb="sm" title="Courses are not listed yet">
          <Text size="sm">
            List the organization's courses once, and each member can have one.{" "}
            <button
              type="button"
              className="link"
              onClick={() => go("settings", undefined, "courses")}
            >
              List them in Settings
            </button>
          </Text>
        </Alert>
      )}
      {!closed && !!courses?.length && typed > 0 && (
        <Alert mb="sm" color="yellow" title="Tracks to check">
          <Text size="sm">
            {typed} {typed === 1 ? "member has" : "members have"} a track that was typed by hand and
            is not on your list.{" "}
            <button
              type="button"
              className="link"
              onClick={() => go("settings", undefined, "courses")}
            >
              Match them in Settings
            </button>
          </Text>
        </Alert>
      )}
      <Group mb="sm" wrap="nowrap">
        <TextInput
          style={{ flex: 1 }}
          placeholder="Find by name, student ID, course, year or status"
          aria-label="Find members"
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
        />
        <CourseFilter value={course} onChange={setCourse} />
      </Group>
      <Loaded query={members}>
        {(all) => {
          const rows = order.rows(all.filter(matches));
          const every = rows.length > 0 && rows.every((m) => picked?.has(m.id));
          return (
            <>
              {picked && (
                <SetCourse
                  members={[...picked]}
                  courses={courses?.filter((c) => !c.retired) ?? []}
                  onDone={() => setPicked(null)}
                />
              )}
              <Panel title="Members" note={`${rows.length} of ${all.length}`}>
                <Table>
                  <Table.Thead>
                    <Table.Tr>
                      {picked && (
                        <Table.Th w={40}>
                          <Checkbox
                            aria-label="Choose everyone listed"
                            checked={every}
                            indeterminate={!every && rows.some((m) => picked.has(m.id))}
                            onChange={() => {
                              const next = new Set(picked);
                              for (const m of rows) every ? next.delete(m.id) : next.add(m.id);
                              setPicked(next);
                            }}
                          />
                        </Table.Th>
                      )}
                      {order.head({ id: "Student ID" })}
                      {order.head({ name: "Name" })}
                      {order.head({ course: "Course" })}
                      {order.head({ year: "Year" })}
                      {order.head({ status: "Status" })}
                      {order.head({ owed: "Still owed" }, { ta: "right" })}
                      <Table.Th />
                    </Table.Tr>
                  </Table.Thead>
                  <Table.Tbody>
                    {rows.length === 0 && (
                      <Empty columns={picked ? 8 : 7}>
                        {all.length ? "No member matches." : "No member yet."}
                      </Empty>
                    )}
                    {rows.map((m) => {
                      const [label, tone] = standing(m);
                      return (
                        <Table.Tr key={m.id}>
                          {picked && (
                            <Table.Td>
                              <Checkbox
                                aria-label={`Choose ${m.name}`}
                                checked={picked.has(m.id)}
                                onChange={(e) => {
                                  const next = new Set(picked);
                                  if (e.currentTarget.checked) next.add(m.id);
                                  else next.delete(m.id);
                                  setPicked(next);
                                }}
                              />
                            </Table.Td>
                          )}
                          <Table.Td className="num">{m.studentId}</Table.Td>
                          <Table.Td>{m.name}</Table.Td>
                          <Table.Td>
                            {m.course}
                            <Text size="xs" c="dimmed">
                              {m.track ?? (m.oldTrack && `“${m.oldTrack}”, to check`)}
                            </Text>
                          </Table.Td>
                          <Table.Td>{YEARS[m.yearLevel ?? ""]}</Table.Td>
                          <Table.Td>
                            <Chip tone={tone}>{label}</Chip>
                          </Table.Td>
                          <Table.Td ta="right">
                            {m.paid ? <Money value={owed(m) ?? 0} /> : null}
                          </Table.Td>
                          <Table.Td ta="right" style={{ whiteSpace: "nowrap" }}>
                            {!closed && (
                              <Button
                                size="compact-xs"
                                variant="subtle"
                                aria-label={`Edit ${m.name}`}
                                onClick={() => setEditing(m)}
                              >
                                Edit
                              </Button>
                            )}
                            <Button
                              size="compact-xs"
                              variant="subtle"
                              aria-label={`Data of ${m.name}`}
                              onClick={() => setData(m)}
                            >
                              Data
                            </Button>
                          </Table.Td>
                        </Table.Tr>
                      );
                    })}
                  </Table.Tbody>
                </Table>
              </Panel>
            </>
          );
        }}
      </Loaded>
      {(editing || dialog === "add") && (
        <MemberModal
          edit={editing}
          year="1"
          onClose={() => {
            setEditing(null);
            setDialog(null);
          }}
        />
      )}
      {data && <MemberDataModal member={data} onClose={() => setData(null)} />}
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

function SetCourse({
  members,
  courses,
  onDone,
}: {
  members: number[];
  courses: { id: number; name: string }[];
  onDone: () => void;
}) {
  const [id, setId] = useState(courses.length === 1 ? String(courses[0]?.id) : null);
  const { busy, error, run } = useAction();
  const name = courses.find((c) => String(c.id) === id)?.name;
  return (
    <Alert mb="sm">
      <Group justify="space-between">
        <Text size="sm">
          Find and tick the members, then choose their course. A track of another course is taken
          off.
        </Text>
        <Group gap="xs">
          <Select
            aria-label="Their course"
            placeholder="Course"
            w={170}
            data={courses.map((c) => ({ value: String(c.id), label: c.name }))}
            value={id}
            onChange={setId}
          />
          <Button
            loading={busy}
            disabled={!id || members.length === 0}
            onClick={async () => {
              if (await run(() => api.setCourse(members, Number(id)))) {
                done(`${members.length} members are now in ${name}.`);
                onDone();
              }
            }}
          >
            {`Set it for ${members.length}`}
          </Button>
        </Group>
      </Group>
      <Problem text={error} />
    </Alert>
  );
}
