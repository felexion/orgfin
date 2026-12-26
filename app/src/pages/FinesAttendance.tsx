// SPDX-License-Identifier: GPL-3.0-or-later
// Who signed in and out of one event.

import { Alert, Button, Group, Stack, Table, Text, TextInput } from "@mantine/core";
import { useDeferredValue, useState } from "react";
import { api, type FineEvent, type FinesRow, type MarkInput, type Missed } from "../api";
import { php } from "../money";
import {
  Chip,
  done,
  Empty,
  FormModal,
  PageTitle,
  Panel,
  Problem,
  showDate,
  useAction,
  useClosed,
  useSorted,
} from "../ui";
import { cell, MEMBER_ORDER, matching, next } from "./attendance";
import { YEARS } from "./Enrollment";
import { FIRST_ROWS } from "./Fines";
import { EventModal } from "./FinesForms";

const WORDS = (missed: Missed) =>
  missed === null ? "not recorded" : missed ? "missed" : "present";

export function Attendance({
  event: e,
  rows,
  onClose,
}: {
  event: FineEvent;
  rows: FinesRow[];
  onClose: () => void;
}) {
  const [typed, setTyped] = useState("");
  const [all, setAll] = useState(false);
  const [dialog, setDialog] = useState<"edit" | "delete" | "leave" | null>(null);
  /** Changed cells only, by member. */
  const [draft, setDraft] = useState<Record<number, MarkInput>>({});
  const { busy, error, run } = useAction();
  const filter = useDeferredValue(typed);
  const order = useSorted<FinesRow, keyof typeof MEMBER_ORDER>("attendance", MEMBER_ORDER);
  const found = order.rows(matching(rows, filter));
  const listed = all ? found : found.slice(0, FIRST_ROWS);

  const saved = (r: FinesRow): MarkInput => {
    const m = r.marks.find((x) => x.eventId === e.id);
    return {
      memberId: r.memberId,
      missedIn: m?.missedIn ?? null,
      missedOut: m?.missedOut ?? null,
    };
  };
  const settled = (r: FinesRow) => {
    const m = r.marks.find((x) => x.eventId === e.id);
    return m?.paid ? "Paid" : m?.waivedReason ? "Waived" : null;
  };
  const closed = useClosed();
  const current = (r: FinesRow) => draft[r.memberId] ?? saved(r);
  const put = (changes: [FinesRow, MarkInput][]) =>
    setDraft((old) => {
      const out = { ...old };
      for (const [r, mark] of changes) {
        const was = saved(r);
        if (was.missedIn === mark.missedIn && was.missedOut === mark.missedOut)
          delete out[r.memberId];
        else out[r.memberId] = mark;
      }
      return out;
    });
  const changes = Object.values(draft);
  const blank = (r: FinesRow) =>
    !settled(r) && (current(r).missedIn === null || current(r).missedOut === null);
  const blanks = found.filter(blank);

  const button = (r: FinesRow, side: "missedIn" | "missedOut") => {
    const mark = current(r);
    const missed = mark[side];
    return (
      <button
        type="button"
        className={`mark ${missed === null ? "" : missed ? "missed" : "present"}`}
        disabled={closed || busy || settled(r) !== null}
        aria-label={`${r.name}, sign-${side === "missedIn" ? "in" : "out"}: ${WORDS(missed)}`}
        onClick={() => put([[r, { ...mark, [side]: next(missed) }]])}
      >
        {cell(missed, e.rate)}
      </button>
    );
  };

  return (
    <>
      <PageTitle
        title={e.name}
        prints={
          <Button
            variant="default"
            disabled={busy}
            onClick={() => (changes.length ? setDialog("leave") : onClose())}
          >
            Back to the sheet
          </Button>
        }
      >
        <Button
          loading={busy}
          disabled={changes.length === 0}
          onClick={async () => {
            if (await run(() => api.saveAttendance(e.id, changes))) {
              setDraft({});
              done("Attendance saved.");
            }
          }}
        >
          {changes.length ? `Save ${changes.length} changed` : "Saved"}
        </Button>
      </PageTitle>
      <Stack gap="md">
        <Group justify="space-between">
          <Text size="sm" c="dimmed">
            {showDate(e.date)}. {php(e.rate)} for each missed sign-in or sign-out.
          </Text>
          {!closed && (
            <Group gap="xs">
              <Button size="compact-sm" variant="subtle" onClick={() => setDialog("edit")}>
                Edit the event
              </Button>
              <Button
                size="compact-sm"
                variant="subtle"
                color="red"
                onClick={() => setDialog("delete")}
              >
                Delete the event
              </Button>
            </Group>
          )}
        </Group>
        {!closed && (
          <Alert>
            <Text size="sm">
              Click a cell to change it: 0 for present, {cell(true, e.rate)} for missed, then blank
              again. The quickest way is to click the ones who missed, then fill the blanks with 0.
            </Text>
          </Alert>
        )}
        <Problem text={error} />
        <Group wrap="nowrap">
          <TextInput
            style={{ flex: 1 }}
            autoFocus
            placeholder="Find by name, student ID, course or year"
            aria-label="Find students"
            value={typed}
            onChange={(x) => setTyped(x.currentTarget.value)}
          />
          {!closed && (
            <Button
              variant="default"
              disabled={busy || blanks.length === 0}
              onClick={() =>
                put(
                  blanks.map((r) => {
                    const m = current(r);
                    return [
                      r,
                      { ...m, missedIn: m.missedIn ?? false, missedOut: m.missedOut ?? false },
                    ];
                  }),
                )
              }
            >
              {`Fill the blanks with 0 (${blanks.length})`}
            </Button>
          )}
        </Group>
        <Panel title="Attendance" note={`${found.length} of ${rows.length} students`}>
          <Table verticalSpacing={6}>
            <Table.Thead>
              <Table.Tr>
                {order.head({ id: "Student ID" })}
                {order.head({ name: "Name" })}
                {order.head({ course: "Course", year: "Year" })}
                <Table.Th w={90}>IN</Table.Th>
                <Table.Th w={90}>OUT</Table.Th>
                <Table.Th w={110} />
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {found.length === 0 && (
                <Empty columns={6}>
                  {rows.length ? "No student matches." : "Add members on the Members page first."}
                </Empty>
              )}
              {listed.map((r) => (
                <Table.Tr key={r.memberId}>
                  <Table.Td className="num">{r.studentId}</Table.Td>
                  <Table.Td>{r.name}</Table.Td>
                  <Table.Td>
                    {[r.course, YEARS[r.yearLevel ?? ""]].filter(Boolean).join(", ")}
                  </Table.Td>
                  <Table.Td>{button(r, "missedIn")}</Table.Td>
                  <Table.Td>{button(r, "missedOut")}</Table.Td>
                  <Table.Td>
                    {settled(r) ? (
                      <Chip tone="good">{settled(r)}</Chip>
                    ) : (
                      draft[r.memberId] && <Chip tone="warn">Not saved</Chip>
                    )}
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
          {found.length > FIRST_ROWS && (
            <Button fullWidth variant="subtle" size="xs" onClick={() => setAll(!all)}>
              {all ? `Show only the first ${FIRST_ROWS}` : `Show all ${found.length}`}
            </Button>
          )}
        </Panel>
      </Stack>
      {dialog === "edit" && <EventModal edit={e} onClose={() => setDialog(null)} />}
      {dialog === "leave" && (
        <FormModal
          title="Leave without saving?"
          submit="Leave without saving"
          danger
          onClose={() => setDialog(null)}
          onSubmit={async () => onClose()}
        >
          <Text size="sm">{changes.length} changed students are not saved yet.</Text>
        </FormModal>
      )}
      {dialog === "delete" && (
        <FormModal
          title={`Delete ${e.name}`}
          submit="Delete the event"
          danger
          onClose={() => setDialog(null)}
          onSubmit={async () => {
            await api.deleteFineEvent(e.id);
            done("Event deleted.");
            onClose();
          }}
        >
          <Text size="sm">
            This deletes the event and the attendance of {e.recorded} students, and it can't be
            undone. An event with a collected fine can't be deleted.
          </Text>
        </FormModal>
      )}
    </>
  );
}
