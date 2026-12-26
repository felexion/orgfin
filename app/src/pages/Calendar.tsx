// SPDX-License-Identifier: GPL-3.0-or-later
// Every money deadline, by month or as a list. A deadline leaves when its
// record is settled. Only meetings are entered here.

import { Button, Group, SegmentedControl, Stack, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import type { Go } from "../App";
import { api, type Deadline, type Meeting } from "../api";
import { php } from "../money";
import { monthName, plusDays, shift, weeks } from "../month";
import {
  Chip,
  DateField,
  done,
  FormModal,
  Loaded,
  PageTitle,
  Panel,
  showDate,
  TextField,
  type Tone,
  today,
} from "../ui";

type Dialog = { is: "meeting"; edit: Meeting } | { is: "notes"; day: Deadline } | { is: "export" };

const asMeeting = (d: Deadline): Meeting => ({
  id: d.id,
  name: d.title,
  date: d.date,
  note: d.detail,
});

/** `open` is a meeting to show. */
export function Calendar({ open, go }: { open: number | undefined; go: Go }) {
  const day = today();
  const query = useQuery({ queryKey: ["deadlines", day], queryFn: () => api.deadlines(day) });
  const [view, setView] = useState("month");
  const [month, setMonth] = useState(day.slice(0, 7));
  const [chosen, setChosen] = useState<Dialog | null>(null);
  const [seen, setSeen] = useState(false);
  const asked = query.data?.find((d) => d.kind === "meeting" && d.id === open);
  const dialog: Dialog | null =
    chosen ?? (asked && !seen ? { is: "meeting", edit: asMeeting(asked) } : null);
  const close = () => {
    setSeen(true);
    setChosen(null);
  };
  const add = (date: string) =>
    setChosen({ is: "meeting", edit: { id: null, name: "", date, note: null } });
  const follow = (d: Deadline) => {
    if (d.kind === "meeting") setChosen({ is: "meeting", edit: asMeeting(d) });
    else if (d.notes.length > 1) setChosen({ is: "notes", day: d });
    else go(d.page, d.id ?? undefined);
  };
  return (
    <>
      <PageTitle title="Calendar">
        <Button
          variant="default"
          disabled={!query.data?.some((d) => d.date >= day)}
          onClick={() => setChosen({ is: "export" })}
        >
          Save for a phone
        </Button>
        <Button onClick={() => add(day)}>Add a meeting</Button>
      </PageTitle>
      <Loaded query={query}>
        {(rows) => (
          <Stack gap="md">
            <Group justify="space-between">
              <SegmentedControl
                aria-label="View"
                data={[
                  { value: "month", label: "Month" },
                  { value: "agenda", label: "Agenda" },
                ]}
                value={view}
                onChange={setView}
              />
              {view === "month" && (
                <Group gap="xs">
                  <Button
                    variant="default"
                    aria-label="Earlier month"
                    onClick={() => setMonth(shift(month, -1))}
                  >
                    &lt;
                  </Button>
                  <Text fw={600} w={150} ta="center" aria-live="polite">
                    {monthName(month)}
                  </Text>
                  <Button
                    variant="default"
                    aria-label="Later month"
                    onClick={() => setMonth(shift(month, 1))}
                  >
                    &gt;
                  </Button>
                  <Button variant="default" onClick={() => setMonth(day.slice(0, 7))}>
                    Today
                  </Button>
                </Group>
              )}
            </Group>
            {view === "month" ? (
              <Month month={month} day={day} rows={rows} onOpen={follow} />
            ) : (
              <Agenda day={day} rows={rows} onOpen={follow} />
            )}
            <Text size="sm" c="dimmed" maw={760}>
              Deadlines come from the records, and leave the calendar once they are settled. Change
              the enrollment and semester dates in Settings.
            </Text>
          </Stack>
        )}
      </Loaded>
      {dialog?.is === "meeting" && <MeetingModal edit={dialog.edit} go={go} onClose={close} />}
      {dialog?.is === "export" && <ExportModal onClose={close} />}
      {dialog?.is === "notes" && (
        <FormModal
          title={`Notes due on ${showDate(dialog.day.date)}`}
          onClose={close}
          onSubmit={async () => undefined}
        >
          {dialog.day.notes.map((n) => (
            <Group key={n.id} justify="space-between" wrap="nowrap">
              <Text size="sm">
                {n.name}, {php(n.amount)}
              </Text>
              <Button
                size="compact-sm"
                variant="default"
                aria-label={`Open the note of ${n.name}`}
                onClick={() => go("notes", n.id)}
              >
                Open
              </Button>
            </Group>
          ))}
        </FormModal>
      )}
    </>
  );
}

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

function Month({
  month,
  day: now,
  rows,
  onOpen,
}: {
  month: string;
  day: string;
  rows: Deadline[];
  onOpen: (d: Deadline) => void;
}) {
  return (
    <table className="month" aria-label={monthName(month)}>
      <thead>
        <tr>
          {WEEKDAYS.map((d) => (
            <th key={d} scope="col">
              {d}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {weeks(month).map((week) => (
          <tr key={week[0]}>
            {week.map((d) => (
              <td
                key={d}
                className={d.startsWith(month) ? undefined : "other"}
                aria-current={d === now ? "date" : undefined}
              >
                <span className="day">{Number(d.slice(8))}</span>
                {rows
                  .filter((r) => r.date === d)
                  .map((r) => (
                    <button
                      type="button"
                      key={r.key}
                      className={r.overdue ? "due late" : `due ${r.kind}`}
                      title={[r.title, r.detail].filter(Boolean).join("\n")}
                      onClick={() => onOpen(r)}
                    >
                      {r.overdue && <b>Overdue: </b>}
                      {r.title}
                    </button>
                  ))}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Agenda({
  day,
  rows,
  onOpen,
}: {
  day: string;
  rows: Deadline[];
  onOpen: (d: Deadline) => void;
}) {
  const week = plusDays(day, 6);
  const parts: [string, Deadline[]][] = [
    ["Overdue", rows.filter((d) => d.overdue)],
    ["Due this week", rows.filter((d) => d.date >= day && d.date <= week)],
    ["Later", rows.filter((d) => d.date > week)],
    ["Past", rows.filter((d) => d.date < day && !d.overdue).reverse()],
  ];
  const some = parts.filter(([, list]) => list.length > 0);
  if (!some.length)
    return (
      <Panel title="Nothing is due" pad>
        <Text size="sm">No deadline is open and no meeting is planned.</Text>
      </Panel>
    );
  return some.map(([title, list]) => (
    <Panel key={title} title={title}>
      <Deadlines rows={list} onOpen={onOpen} />
    </Panel>
  ));
}

const KIND: Record<Deadline["kind"], string> = {
  receipts: "Receipts",
  report: "Report",
  notes: "Notes",
  enrollment: "Enrollment",
  deposit: "Deposit",
  close: "Semester",
  meeting: "Meeting",
};

/** Deadlines one under another, for a page that is not the calendar. */
export function DeadlineList({ rows, go }: { rows: Deadline[]; go: Go }) {
  return <Deadlines rows={rows} onOpen={(d) => go(d.page, d.id ?? undefined)} />;
}

function Deadlines({ rows, onOpen }: { rows: Deadline[]; onOpen: (d: Deadline) => void }) {
  const tone = (d: Deadline): Tone | undefined => (d.overdue ? "bad" : undefined);
  return (
    <div className="checks">
      {rows.map((d) => (
        <div key={d.key}>
          <div style={{ width: 92, flex: "none" }}>
            <Chip tone={tone(d)}>{KIND[d.kind]}</Chip>
          </div>
          <Text size="sm" w={104} style={{ flex: "none" }}>
            {showDate(d.date)}
          </Text>
          <div style={{ flex: 1 }}>
            <Text size="sm" fw={600}>
              {d.title}
            </Text>
            {d.detail && (
              <Text size="sm" c="dimmed">
                {d.detail}
              </Text>
            )}
          </div>
          <Button
            size="compact-sm"
            variant="default"
            aria-label={`Open: ${d.title}, ${showDate(d.date)}`}
            onClick={() => onOpen(d)}
          >
            Open
          </Button>
        </div>
      ))}
    </div>
  );
}

function MeetingModal({ edit, go, onClose }: { edit: Meeting; go: Go; onClose: () => void }) {
  const [m, setM] = useState(edit);
  const [removing, setRemoving] = useState(false);
  const id = edit.id;
  if (removing && id !== null)
    return (
      <FormModal
        title="Remove the meeting"
        submit="Remove it"
        danger
        onClose={() => setRemoving(false)}
        onSubmit={async () => {
          await api.removeMeeting(id);
          done("Meeting removed.");
          onClose();
          return false;
        }}
      >
        <Text size="sm">
          {edit.name}, {showDate(edit.date)}, leaves the calendar. Reports that were made for it
          stay.
        </Text>
      </FormModal>
    );
  return (
    <FormModal
      title={id === null ? "Add a meeting" : "Meeting"}
      submit="Save"
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        await api.saveMeeting(m);
        done("Meeting saved.");
      }}
      extra={
        id !== null && (
          <>
            <Button variant="subtle" color="red" onClick={() => setRemoving(true)}>
              Remove
            </Button>
            <Button
              variant="default"
              onClick={() => go("statements", undefined, `MR:${edit.name}`)}
            >
              Make its report
            </Button>
          </>
        )
      }
    >
      <TextField
        label="Meeting"
        placeholder="2nd General Assembly"
        required
        data-autofocus
        value={m.name}
        onChange={(name) => setM({ ...m, name })}
      />
      <DateField label="Day" required value={m.date} onChange={(date) => setM({ ...m, date })} />
      <TextField
        label="Note"
        description="Such as the time and the place. It stays in the books."
        value={m.note ?? ""}
        onChange={(note) => setM({ ...m, note })}
      />
    </FormModal>
  );
}

function ExportModal({ onClose }: { onClose: () => void }) {
  return (
    <FormModal
      title="Save the deadlines for a phone"
      submit="Choose where to save"
      onClose={onClose}
      onSubmit={async () => {
        const path = await save({
          title: "Save the deadlines",
          defaultPath: `OrgFin deadlines ${today()}.ics`,
          filters: [{ name: "Calendar file", extensions: ["ics"] }],
        });
        if (!path) return false;
        const n = await api.exportDeadlines(path, today());
        done(n === 1 ? "File saved with 1 deadline." : `File saved with ${n} deadlines.`);
      }}
    >
      <Text size="sm">
        The file has every deadline and meeting from today on, with an alert the day before. Send it
        to your phone and open it there to add them to its calendar.
      </Text>
      <Text size="sm">
        It names no member and no payee, because phone calendars are often copied to the internet.
        It does have project names, meeting names and amounts of notes.
      </Text>
      <Text size="sm">
        It does not update by itself. Save and open a new one when dates change, and delete what is
        settled from your phone.
      </Text>
    </FormModal>
  );
}
