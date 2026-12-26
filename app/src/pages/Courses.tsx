// SPDX-License-Identifier: GPL-3.0-or-later
// The organization's courses, each with its own tracks.

import { ActionIcon, Button, Card, Group, Select, Stack, Table, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type Course, type CourseInput, type OldTrack } from "../api";
import { Chip, done, nextKey, Panel, Problem, TextField, useAction } from "../ui";

interface TrackEdit {
  key: number;
  id: number | null;
  name: string;
  retired: boolean;
  used: boolean;
}

export interface CourseEdit extends Omit<TrackEdit, "key"> {
  key: number;
  fullName: string;
  tracks: TrackEdit[];
}

export const editable = (courses: Course[]): CourseEdit[] =>
  courses.map((c) => ({
    ...c,
    key: nextKey(),
    fullName: c.fullName ?? "",
    tracks: c.tracks.map((t) => ({ ...t, key: nextKey() })),
  }));

export const toCourses = (edits: CourseEdit[]): CourseInput[] =>
  edits.map(({ id, name, fullName, retired, tracks }) => ({
    id,
    name,
    fullName,
    retired,
    tracks: tracks.map((t) => ({ id: t.id, name: t.name, retired: t.retired })),
  }));

const blank = () => ({ key: nextKey(), id: null, name: "", retired: false, used: false });

/** The list with one entry a step up or down. */
function moved<T extends { key: number }>(list: T[], key: number, step: number): T[] {
  const from = list.findIndex((x) => x.key === key);
  const item = list[from];
  const to = from + step;
  if (!item || to < 0 || to >= list.length) return list;
  const rest = list.filter((x) => x.key !== key);
  return [...rest.slice(0, to), item, ...rest.slice(to)];
}

/** Up, down, and removing, or retiring what is already recorded. */
function Handles<T extends TrackEdit | CourseEdit>({
  list,
  item,
  onChange,
}: {
  list: T[];
  item: T;
  onChange: (list: T[]) => void;
}) {
  const at = list.indexOf(item);
  const name = item.name || "the new one";
  const step = (by: number, label: string, sign: string) => (
    <ActionIcon
      variant="subtle"
      color="gray"
      aria-label={`Move ${name} ${label}`}
      disabled={at + by < 0 || at + by >= list.length}
      onClick={() => onChange(moved(list, item.key, by))}
    >
      {sign}
    </ActionIcon>
  );
  return (
    <Group gap={0} wrap="nowrap" mt={4}>
      {step(-1, "up", "↑")}
      {step(1, "down", "↓")}
      <Button
        w={92}
        size="compact-sm"
        variant="subtle"
        color="gray"
        aria-label={`${item.used ? (item.retired ? "Bring back" : "Retire") : "Remove"} ${name}`}
        onClick={() =>
          onChange(
            item.used
              ? list.map((x) => (x.key === item.key ? { ...x, retired: !x.retired } : x))
              : list.filter((x) => x.key !== item.key),
          )
        }
      >
        {item.used ? (item.retired ? "Bring back" : "Retire") : "Remove"}
      </Button>
    </Group>
  );
}

export function CourseFields({
  value,
  onChange,
}: {
  value: CourseEdit[];
  onChange: (value: CourseEdit[]) => void;
}) {
  const change = (key: number, part: Partial<CourseEdit>) =>
    onChange(value.map((c) => (c.key === key ? { ...c, ...part } : c)));
  return (
    <Stack>
      <Text size="sm">
        List every course your members come from. Fees are the same for all of them. A course can
        have its own tracks, or none.
      </Text>
      {value.map((c) => (
        <Card withBorder key={c.key}>
          <Stack gap="xs">
            <Group wrap="nowrap" align="flex-end">
              <TextField
                label="Course"
                placeholder="BS IT"
                required
                w={150}
                value={c.name}
                onChange={(name) => change(c.key, { name })}
              />
              <TextField
                label="Full name, for printed papers"
                placeholder="Bachelor of Science in Information Technology"
                style={{ flex: 1 }}
                value={c.fullName}
                onChange={(fullName) => change(c.key, { fullName })}
              />
              <Handles list={value} item={c} onChange={onChange} />
            </Group>
            {c.retired && (
              <Text size="xs" c="dimmed">
                <Chip>Retired</Chip> New members can't have it. Those who have it keep it.
              </Text>
            )}
            {c.tracks.map((t, i) => (
              <Group key={t.key} wrap="nowrap" ml="xl" align="center">
                <TextField
                  aria-label={`Track ${i + 1} of ${c.name || "the new course"}`}
                  placeholder="Track"
                  required
                  style={{ flex: 1 }}
                  value={t.name}
                  onChange={(name) =>
                    change(c.key, {
                      tracks: c.tracks.map((x) => (x.key === t.key ? { ...x, name } : x)),
                    })
                  }
                />
                {t.retired && <Chip>Retired</Chip>}
                <Handles
                  list={c.tracks}
                  item={t}
                  onChange={(tracks) => change(c.key, { tracks })}
                />
              </Group>
            ))}
            <Button
              ml="xl"
              size="compact-sm"
              variant="light"
              style={{ alignSelf: "flex-start" }}
              onClick={() => change(c.key, { tracks: [...c.tracks, blank()] })}
            >
              Add a track
            </Button>
          </Stack>
        </Card>
      ))}
      <Button
        variant="light"
        style={{ alignSelf: "flex-start" }}
        onClick={() => onChange([...value, { ...blank(), fullName: "", tracks: [] }])}
      >
        Add a course
      </Button>
    </Stack>
  );
}

/** Tracks typed by hand before there was a list, for the treasurer to match. */
export function OldTracks({ courses }: { courses: Course[] }) {
  const old = useQuery({ queryKey: ["old tracks"], queryFn: api.oldTracks }).data ?? [];
  if (old.length === 0 || courses.length === 0) return null;
  return (
    <Panel title="Tracks typed by hand" note="not on the list above">
      <Table>
        <Table.Tbody>
          {old.map((o) => (
            <OldRow key={`${o.courseId}|${o.text}`} old={o} courses={courses} />
          ))}
        </Table.Tbody>
      </Table>
      <Text size="xs" c="dimmed" p="sm">
        Choose what each one means, or add it to the list above and save: a text that matches the
        list exactly is matched by itself.
      </Text>
    </Panel>
  );
}

const NONE = "none";

function OldRow({ old: o, courses }: { old: OldTrack; courses: Course[] }) {
  const [to, setTo] = useState<string | null>(null);
  const { busy, error, run } = useAction();
  const own = courses.filter((c) => o.courseId === null || c.id === o.courseId);
  const usable = own.filter((c) => !c.retired || c.id === o.courseId);
  // "3" is a course, and "3/7" is a track of it.
  const data = [
    ...usable.flatMap((c) => [
      { value: `${c.id}`, label: `${c.name}, no track` },
      ...c.tracks
        .filter((t) => !t.retired)
        .map((t) => ({ value: `${c.id}/${t.id}`, label: `${c.name}, ${t.name}` })),
    ]),
    ...(o.courseId === null ? [{ value: NONE, label: "Neither. Clear the text" }] : []),
  ];
  return (
    <Table.Tr>
      <Table.Td>
        “{o.text}”
        <Text size="xs" c="dimmed">
          {[o.course, `${o.members} ${o.members === 1 ? "member" : "members"}`]
            .filter(Boolean)
            .join(", ")}
        </Text>
        <Problem text={error} />
      </Table.Td>
      <Table.Td>
        <Select
          aria-label={`What ${o.text} means`}
          placeholder="Choose what it means"
          searchable
          data={data}
          value={to}
          onChange={setTo}
        />
      </Table.Td>
      <Table.Td ta="right" w={100}>
        <Button
          size="xs"
          variant="default"
          loading={busy}
          disabled={!to}
          aria-label={`Match ${o.text}`}
          onClick={() =>
            run(async () => {
              const [course, track] = to === NONE ? [] : (to ?? "").split("/").map(Number);
              await api.settleTrack(o.text, o.courseId, {
                course: course ?? null,
                track: track ?? null,
              });
              done("Matched.");
            })
          }
        >
          Match
        </Button>
      </Table.Td>
    </Table.Tr>
  );
}
