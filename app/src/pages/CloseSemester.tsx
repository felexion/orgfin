// SPDX-License-Identifier: GPL-3.0-or-later
// Ending a semester or a school year: what is left to do, the last cash count,
// and the next semester. Nothing is saved before the last step.

import {
  Alert,
  Button,
  Group,
  SegmentedControl,
  Select,
  Stack,
  Stepper,
  Table,
  Text,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type Officer, type Preparation, type Settings } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  DateField,
  dayAfter,
  done,
  IF_KNOWN,
  Loaded,
  later,
  Money,
  PageTitle,
  Panel,
  ParsedField,
  Problem,
  showDate,
  TextField,
  type Tone,
  today,
  useAction,
  useSettings,
} from "../ui";
import { CashCount, type CashCounted, NOTHING } from "./EnrollmentForms";
import { type Draft, draft, FeeFields, toFees } from "./Fees";
import { OfficerFields } from "./fields";
import { useOfficer } from "./NotesForms";

const STEPS = ["Checklist", "Cash count", "Next semester", "Fees", "Close"];

export function CloseSemester({
  schoolYear,
  go,
  hasPassphrase,
  onCancel,
}: {
  /** Ends the school year too, so that the next semester starts a new one. */
  schoolYear: boolean;
  go: Go;
  hasPassphrase: boolean;
  onCancel: () => void;
}) {
  const day = today();
  const query = useQuery({
    queryKey: ["prepare close", day],
    queryFn: () => api.prepareClose(day),
  });
  const settings = useSettings().data;
  return (
    <>
      <PageTitle title={schoolYear ? "End the school year" : "End the semester"}>
        <Button variant="default" onClick={onCancel}>
          Not now
        </Button>
      </PageTitle>
      <Loaded query={query}>
        {(p) =>
          settings && (
            <Wizard
              schoolYear={schoolYear}
              plan={p}
              settings={settings}
              go={go}
              hasPassphrase={hasPassphrase}
            />
          )
        }
      </Loaded>
    </>
  );
}

const MARK: Record<Preparation["checks"][number]["level"], [string, Tone]> = {
  stop: ["To do", "bad"],
  look: ["Look", "warn"],
  fine: ["Done", "good"],
};

interface Place extends CashCounted {
  note: string;
}

function Wizard({
  schoolYear,
  plan: p,
  settings,
  go,
  hasPassphrase,
}: {
  schoolYear: boolean;
  plan: Preparation;
  settings: Settings;
  go: Go;
  hasPassphrase: boolean;
}) {
  const treasurer = useOfficer("treasurer");
  const [step, setStep] = useState(0);
  const [counts, setCounts] = useState<Record<number, Place>>({});
  const now = settings.semester.term;
  const [term, setTerm] = useState(schoolYear ? "1" : now === "1" ? "2" : "summer");
  const [year, setYear] = useState(p.followingYear);
  const [expected, setExpected] = useState(p.next.expectedMembers);
  const [fees, setFees] = useState<Draft[]>(() => p.next.fees.map((f) => draft(f)));
  const [date, setDate] = useState(later(p.lastEntry ?? "", today()));
  const [dates, setDates] = useState({
    // After this semester ends and, for a new school year, not before that starts.
    startsOn: later(
      dayAfter(later(date, settings.semester.startsOn)),
      schoolYear ? p.followingYear.startsOn : "",
    ),
    endsOn: "",
    enrollmentEndsOn: "",
  });
  // The adviser is often the same one.
  const [officers, setOfficers] = useState<Officer[]>(() =>
    settings.officers
      .filter((o) => o.role === "adviser")
      .map(({ role, fullName, printedTitle }) => ({ role, fullName, printedTitle })),
  );
  const [others, setOthers] = useState(false);
  const turnover = schoolYear && others;
  const [by, setBy] = useState<string | null>(null);
  const { busy, error, run } = useAction();
  const [wrong, setWrong] = useState<string | null>(null);

  const label = `${{ "1": "1st semester", "2": "2nd semester" }[term] ?? "Summer"}, AY ${
    schoolYear ? year.label : settings.academicYear.label
  }`;
  const stopped = !hasPassphrase || p.checks.some((c) => c.level === "stop");
  const last = step === STEPS.length - 1;
  const put = (id: number, part: Partial<Place>) => {
    setWrong(null);
    setCounts((o) => ({ ...o, [id]: { ...NOTHING, note: "", ...o[id], ...part } }));
  };

  const draftReport = () => run(() => api.previewTurnover(officers, date));

  /** Says what keeps this step from being done. */
  function problem(): string | null {
    if (step === 1)
      for (const x of p.places)
        if ((counts[x.locationId]?.cash ?? null) === null)
          return `Count the cash in ${x.name}. Type 0 when it is empty.`;
    if (step === 2) {
      if (dates.startsOn <= settings.semester.startsOn)
        return "The next semester has to start after this one did.";
      if (dates.endsOn && dates.endsOn <= dates.startsOn)
        return "The semester has to end after it starts.";
    }
    if (step === 3) {
      try {
        toFees(fees);
      } catch (e) {
        return String((e as Error).message);
      }
      if (fees.length && !fees.some((f) => !f.optional))
        return "Add the fee that every member pays.";
    }
    return null;
  }

  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        const found = problem();
        setWrong(found);
        if (found || busy) return;
        if (!last) return setStep(step + 1);
        const ok = await run(() =>
          api.closeSemester({
            date,
            by: by ?? treasurer,
            counts: p.places.map((x) => ({
              locationId: x.locationId,
              counted: counts[x.locationId]?.cash ?? 0,
              note: counts[x.locationId]?.note ?? null,
            })),
            next: {
              academicYear: schoolYear ? year : settings.academicYear,
              semester: { term, ...dates },
              expectedMembers: expected,
              fees: toFees(fees),
            },
            turnover: turnover ? officers : null,
          }),
        );
        if (ok) {
          done(`The ${schoolYear ? "school year" : "semester"} has ended. ${label} is open.`);
          // What is left to hand over is on the Semesters page.
          go(turnover ? "semesters" : "overview");
        }
      }}
    >
      <Stepper active={step} size="xs" mb="lg">
        {STEPS.map((s) => (
          <Stepper.Step key={s} label={s} />
        ))}
      </Stepper>
      <Stack maw={860}>
        {step === 0 && (
          <>
            {!hasPassphrase && (
              <Alert color="orange" title="Set a backup passphrase first">
                <Stack gap="xs" align="flex-start">
                  <Text size="sm">
                    OrgFin makes a backup before it closes a semester, and needs the passphrase for
                    it.
                  </Text>
                  <Button size="xs" color="orange" onClick={() => go("backup")}>
                    Set up backups
                  </Button>
                </Stack>
              </Alert>
            )}
            <Panel title="Before closing">
              <div className="checks">
                {p.checks.map((c) => (
                  <div key={c.title}>
                    <Chip tone={MARK[c.level][1]}>{MARK[c.level][0]}</Chip>
                    <div style={{ flex: 1 }}>
                      <Text size="sm" fw={600}>
                        {c.title}
                      </Text>
                      {c.details.map((d) => (
                        <Text size="sm" c="dimmed" key={d}>
                          {d}
                        </Text>
                      ))}
                    </div>
                    {c.level !== "fine" && c.page && (
                      <Button
                        size="compact-sm"
                        variant="default"
                        aria-label={`Go to: ${c.title}`}
                        onClick={() => c.page && go(c.page)}
                      >
                        Go there
                      </Button>
                    )}
                  </div>
                ))}
              </div>
            </Panel>
            {schoolYear && (
              <Group>
                <Button size="xs" variant="default" disabled={busy} onClick={draftReport}>
                  See a draft of the turnover report
                </Button>
                <Text size="sm" c="dimmed">
                  For new officers. It lists what is not finished yet, and takes no number.
                </Text>
              </Group>
            )}
          </>
        )}
        {step === 1 && (
          <>
            <Text size="sm">
              Count the cash one last time. A bank account is not counted here: compare it with the
              passbook.
            </Text>
            {p.places.map((x) => {
              const cash = counts[x.locationId]?.cash ?? null;
              const off = cash === null ? 0 : cash - x.expected;
              return (
                <Panel
                  key={x.locationId}
                  title={x.name}
                  note={`${php(x.expected)} in the books`}
                  pad
                >
                  <Stack gap="sm">
                    {/* Kept as counted when someone steps back. */}
                    {cash !== null && (
                      <Text size="sm" fw={600}>
                        Counted: {php(cash)}
                        {off !== 0 && `, ${php(Math.abs(off))} ${off < 0 ? "short" : "over"}`}
                      </Text>
                    )}
                    <CashCount onChange={(count) => put(x.locationId, count)} />
                    {off !== 0 && (
                      <TextField
                        label="Why does it differ?"
                        description="Kept with the count. The books keep their own amount."
                        required
                        value={counts[x.locationId]?.note ?? ""}
                        onChange={(note) => put(x.locationId, { note })}
                      />
                    )}
                  </Stack>
                </Panel>
              );
            })}
          </>
        )}
        {step === 2 && (
          <>
            {now === "1" && !schoolYear && (
              <Select
                label="Next semester"
                allowDeselect={false}
                data={[
                  { value: "2", label: "2nd semester" },
                  { value: "summer", label: "Summer" },
                ]}
                value={term}
                onChange={(v) => v && setTerm(v)}
              />
            )}
            {(now !== "1" || schoolYear) && (
              <Text size="sm">
                Next: <b>{label}</b>
              </Text>
            )}
            {schoolYear && (
              <>
                <Group grow align="flex-start">
                  <TextField
                    label="Academic year"
                    placeholder="2027-2028"
                    required
                    value={year.label}
                    onChange={(label) => setYear({ ...year, label })}
                  />
                  <DateField
                    label="Year starts"
                    required
                    value={year.startsOn}
                    onChange={(startsOn) => setYear({ ...year, startsOn })}
                  />
                  <DateField
                    label="Year ends"
                    description={IF_KNOWN}
                    inputWrapperOrder={["label", "input", "description"]}
                    value={year.endsOn ?? ""}
                    onChange={(endsOn) => setYear({ ...year, endsOn })}
                  />
                </Group>
                <SegmentedControl
                  aria-label="Officers of the new school year"
                  data={[
                    { value: "same", label: "The same officers stay" },
                    { value: "new", label: "New officers take over" },
                  ]}
                  value={others ? "new" : "same"}
                  onChange={(v) => setOthers(v === "new")}
                />
                {others ? (
                  <Panel title="New officers" note="as printed on papers">
                    <OfficerFields value={officers} onChange={setOfficers} />
                  </Panel>
                ) : (
                  <Text size="sm" c="dimmed">
                    You can still change a name in Settings afterwards.
                  </Text>
                )}
              </>
            )}
            <Group grow align="flex-start">
              <DateField
                label="Semester starts"
                description="Leave this if you don't know yet"
                inputWrapperOrder={["label", "input", "description"]}
                required
                value={dates.startsOn}
                onChange={(startsOn) => setDates({ ...dates, startsOn })}
              />
              <DateField
                label="Semester ends"
                description={IF_KNOWN}
                inputWrapperOrder={["label", "input", "description"]}
                value={dates.endsOn}
                onChange={(endsOn) => setDates({ ...dates, endsOn })}
              />
              <DateField
                label="Enrollment ends"
                description="For the deposit reminder"
                inputWrapperOrder={["label", "input", "description"]}
                value={dates.enrollmentEndsOn}
                onChange={(enrollmentEndsOn) => setDates({ ...dates, enrollmentEndsOn })}
              />
            </Group>
            <ParsedField
              label="Members you expect"
              description="Sets how many fee notes may be written. It starts at this semester's number."
              inputWrapperOrder={["label", "input", "description"]}
              maw={320}
              value={expected}
              onChange={setExpected}
              parse={(t) => (/^\d{1,6}$/.test(t.trim()) ? Number(t) : null)}
              format={String}
              problem="Type a whole number, such as 250"
            />
          </>
        )}
        {step === 3 && (
          <>
            <Text size="sm">
              These are this semester's fees. Change what is different next semester. They can still
              change until the first member pays.
            </Text>
            <FeeFields rows={fees} onChange={setFees} />
            <Group>
              {!fees.some((f) => !f.optional) && (
                <Button variant="default" onClick={() => setFees((o) => [draft(), ...o])}>
                  Add the fee every member pays
                </Button>
              )}
              <Button
                variant="default"
                onClick={() => setFees((o) => [...o, draft(undefined, true)])}
              >
                Add an optional item
              </Button>
            </Group>
            <Text size="sm" c="dimmed">
              Every fund of this semester is made again, starting at zero. You can add more in
              Settings.
            </Text>
          </>
        )}
        {last && (
          <>
            <Panel
              title="What moves on"
              note={`to Funds from the Previous ${turnover ? "Administration" : "Semester"}`}
            >
              <Table>
                <Table.Tbody>
                  {p.leftovers.map((l) => (
                    <Table.Tr key={l.fund}>
                      <Table.Td>{l.fund}</Table.Td>
                      <Table.Td ta="right">
                        <Money value={l.amount} />
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
                <Table.Tfoot>
                  <Table.Tr>
                    <Table.Th>Total</Table.Th>
                    <Table.Th ta="right">
                      <Money value={sum(p.leftovers.map((l) => l.amount))} />
                    </Table.Th>
                  </Table.Tr>
                </Table.Tfoot>
              </Table>
            </Panel>
            <Text size="sm">
              Next: <b>{label}</b>, from {showDate(dates.startsOn)}
              {dates.endsOn && ` to ${showDate(dates.endsOn)}`}.
            </Text>
            <Group grow align="flex-start">
              <DateField label="The semester ended on" required value={date} onChange={setDate} />
              <TextField label="Closed by" required value={by ?? treasurer} onChange={setBy} />
            </Group>
            {turnover && (
              <Alert title="This turns the books over to the new officers">
                <Stack gap="xs" align="flex-start">
                  <Text size="sm">
                    The new officers can spend this money only by a resolution. OrgFin makes a
                    numbered Turnover Report for both Treasurers to sign.
                  </Text>
                  <Button size="xs" variant="default" disabled={busy} onClick={draftReport}>
                    See a draft of the report
                  </Button>
                </Stack>
              </Alert>
            )}
            <Alert color="orange" title="A closed semester can't be opened again to change it">
              <Text size="sm">
                OrgFin makes a backup first, then closes it. You can still read and print
                everything. Unpaid notes, fines and fees stay with the members, and can be collected
                next semester.
              </Text>
            </Alert>
          </>
        )}
        <Problem text={wrong ?? error} />
        <Group justify="space-between">
          <Button
            variant="default"
            disabled={busy || step === 0}
            onClick={() => {
              setWrong(null);
              setStep(step - 1);
            }}
          >
            Back
          </Button>
          <Button
            type="submit"
            loading={busy}
            disabled={step === 0 && stopped}
            color={last ? "red" : undefined}
          >
            {!last
              ? "Next"
              : turnover
                ? "Turn over the books"
                : schoolYear
                  ? "End the school year"
                  : "End the semester"}
          </Button>
        </Group>
      </Stack>
    </form>
  );
}
