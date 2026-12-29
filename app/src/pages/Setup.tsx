// SPDX-License-Identifier: GPL-3.0-or-later
// First run: everything OrgFin needs before the first entry.

import {
  Button,
  Card,
  Checkbox,
  Container,
  Group,
  Select,
  Stack,
  Stepper,
  Table,
  Text,
  Title,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type FundInput, type ImageSlot, type LocationInput, type SetupInput } from "../api";
import { DateField, IF_KNOWN, Loaded, nextKey, Problem, TextField, today, useAction } from "../ui";
import { type CourseEdit, CourseFields, toCourses } from "./Courses";
import {
  FundFields,
  LocationFields,
  OfficerFields,
  OrganizationFields,
  PageFields,
} from "./fields";
import { pickImage } from "./Settings";

type Keyed<T> = T & { key: number };

export function Setup({ onBack }: { onBack: () => void }) {
  const funds = useQuery({ queryKey: ["default funds"], queryFn: api.defaultFunds });
  return <Loaded query={funds}>{(f) => <Wizard defaults={f} onBack={onBack} />}</Loaded>;
}

const STEPS = ["Organization", "Courses", "School year", "Officers", "Funds", "Places", "Paper"];
const IMAGES: [ImageSlot, string][] = [
  ["logo", "Logo"],
  ["header", "Header banner"],
  ["footer", "Footer banner"],
  ["background", "Background"],
];

function Wizard({ defaults, onBack }: { defaults: FundInput[]; onBack: () => void }) {
  const [step, setStep] = useState(0);
  const [v, setV] = useState<Omit<SetupInput, "funds" | "locations" | "courses">>(() => {
    // The school year starts around August.
    const [y = 0, m = 0] = today().split("-").map(Number);
    const first = m >= 7 ? y : y - 1;
    return {
      organization: {
        name: "",
        shortCode: "",
        parentUnit: "",
        institution: "",
        contact: "",
        contingencyBp: 1000,
        receiptDueDays: 7,
        liquidationDueDays: 15,
        privacyContact: null,
        retentionYears: null,
      },
      academicYear: {
        label: `${first}-${first + 1}`,
        startsOn: `${first}-08-01`,
        endsOn: null,
      },
      semester: { term: "1", startsOn: "", endsOn: null, enrollmentEndsOn: "" },
      officers: [],
      page: {
        paper: "a4",
        halfPage: false,
        marginTopMm: 15,
        marginBottomMm: 15,
        marginLeftMm: 18,
        marginRightMm: 18,
      },
    };
  });
  const [funds, setFunds] = useState<(Keyed<FundInput> & { keep: boolean })[]>(() =>
    defaults.map((f) => ({ ...f, key: nextKey(), keep: true })),
  );
  const [places, setPlaces] = useState<Keyed<LocationInput>[]>(() => [
    { key: nextKey(), kind: "bank", name: "Savings account", bankName: "", accountRef: "" },
    { key: nextKey(), kind: "cash_on_hand", name: "Cash on Hand", bankName: "", accountRef: "" },
    { key: nextKey(), kind: "petty_cash", name: "Petty Cash", bankName: "", accountRef: "" },
  ]);
  const [courses, setCourses] = useState<CourseEdit[]>([]);
  const [images, setImages] = useState<Partial<Record<ImageSlot, string>>>({});
  const { busy, error, run } = useAction();
  const set = (part: Partial<typeof v>) => setV((o) => ({ ...o, ...part }));
  const last = step === STEPS.length - 1;

  async function finish() {
    await api.setup({
      ...v,
      courses: toCourses(courses),
      funds: funds
        .filter((f) => f.keep)
        .map(({ code, name, role, restricted }) => ({ code, name, role, restricted })),
      locations: places.map(({ kind, name, bankName, accountRef }) => ({
        kind,
        name,
        bankName,
        accountRef,
      })),
    });
    // Set up now. An image that fails can be picked again in Settings.
    for (const [slot, path] of Object.entries(images)) {
      await api.setImage(slot as ImageSlot, path);
    }
  }

  return (
    <Container size="md" py="xl">
      <Title order={2} mb="lg">
        Set up OrgFin
      </Title>
      <Stepper active={step} size="xs" mb="lg">
        {STEPS.map((s) => (
          <Stepper.Step key={s} label={s} />
        ))}
      </Stepper>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (last) run(finish);
          else setStep(step + 1);
        }}
      >
        <Stack>
          {step === 0 && (
            <OrganizationFields
              value={v.organization}
              onChange={(organization) => set({ organization })}
            />
          )}
          {step === 1 && (
            <>
              <CourseFields value={courses} onChange={setCourses} />
              <Text size="sm" c="dimmed">
                You can also add them later, in Settings.
              </Text>
            </>
          )}
          {step === 2 && (
            <>
              <Group grow align="flex-start">
                <TextField
                  label="Academic year"
                  placeholder="2026-2027"
                  required
                  value={v.academicYear.label}
                  onChange={(label) => set({ academicYear: { ...v.academicYear, label } })}
                />
                <DateField
                  label="Starts"
                  required
                  value={v.academicYear.startsOn}
                  onChange={(startsOn) => set({ academicYear: { ...v.academicYear, startsOn } })}
                />
                <DateField
                  label="Ends"
                  description={IF_KNOWN}
                  inputWrapperOrder={["label", "input", "description"]}
                  value={v.academicYear.endsOn ?? ""}
                  onChange={(endsOn) => set({ academicYear: { ...v.academicYear, endsOn } })}
                />
              </Group>
              <Group grow align="flex-start">
                <Select
                  label="Current semester"
                  allowDeselect={false}
                  data={[
                    { value: "1", label: "1st semester" },
                    { value: "2", label: "2nd semester" },
                    { value: "summer", label: "Summer" },
                  ]}
                  value={v.semester.term}
                  onChange={(term) => term && set({ semester: { ...v.semester, term } })}
                />
                <DateField
                  label="Starts"
                  required
                  value={v.semester.startsOn}
                  onChange={(startsOn) => set({ semester: { ...v.semester, startsOn } })}
                />
                <DateField
                  label="Ends"
                  description={IF_KNOWN}
                  inputWrapperOrder={["label", "input", "description"]}
                  value={v.semester.endsOn ?? ""}
                  onChange={(endsOn) => set({ semester: { ...v.semester, endsOn } })}
                />
                <DateField
                  label="Enrollment ends"
                  description="For the deposit reminder"
                  inputWrapperOrder={["label", "input", "description"]}
                  value={v.semester.enrollmentEndsOn ?? ""}
                  onChange={(enrollmentEndsOn) =>
                    set({ semester: { ...v.semester, enrollmentEndsOn } })
                  }
                />
              </Group>
            </>
          )}
          {step === 3 && (
            <OfficerFields value={v.officers} onChange={(officers) => set({ officers })} />
          )}
          {step === 4 && (
            <>
              <Text size="sm">
                Untick what the organization doesn't use. A restricted fund can be spent only when a
                resolution names it.
              </Text>
              <Table verticalSpacing={6}>
                <Table.Tbody>
                  {funds.map((f) => {
                    const change = (part: Partial<typeof f>) =>
                      setFunds((o) => o.map((x) => (x.key === f.key ? { ...x, ...part } : x)));
                    return (
                      <Table.Tr key={f.key}>
                        <Table.Td w={40}>
                          <Checkbox
                            aria-label={`Use ${f.name || "this fund"}`}
                            checked={f.keep}
                            onChange={(e) => change({ keep: e.currentTarget.checked })}
                          />
                        </Table.Td>
                        <Table.Td>
                          <TextField
                            aria-label={`Name of ${f.code || "the new fund"}`}
                            required={f.keep}
                            disabled={!f.keep}
                            value={f.name}
                            onChange={(name) => change({ name })}
                          />
                        </Table.Td>
                        <Table.Td w={150}>
                          <Checkbox
                            label="Restricted"
                            disabled={!f.keep}
                            checked={f.restricted}
                            onChange={(e) => change({ restricted: e.currentTarget.checked })}
                          />
                        </Table.Td>
                      </Table.Tr>
                    );
                  })}
                </Table.Tbody>
              </Table>
              <NewFund
                onAdd={(f) => setFunds((o) => [...o, { ...f, key: nextKey(), keep: true }])}
              />
            </>
          )}
          {step === 5 && (
            <>
              {places.map((p) => (
                <Card withBorder key={p.key}>
                  <Stack gap="xs">
                    <LocationFields
                      value={p}
                      onChange={(n) =>
                        setPlaces((o) => o.map((x) => (x.key === p.key ? { ...x, ...n } : x)))
                      }
                    />
                    <Button
                      variant="subtle"
                      color="gray"
                      size="compact-sm"
                      style={{ alignSelf: "flex-end" }}
                      aria-label={`Remove ${p.name}`}
                      onClick={() => setPlaces((o) => o.filter((x) => x.key !== p.key))}
                    >
                      Remove
                    </Button>
                  </Stack>
                </Card>
              ))}
              <Button
                variant="light"
                style={{ alignSelf: "flex-start" }}
                onClick={() =>
                  setPlaces((o) => [
                    ...o,
                    { key: nextKey(), kind: "bank", name: "", bankName: "", accountRef: "" },
                  ])
                }
              >
                Add another place
              </Button>
            </>
          )}
          {step === 6 && (
            <>
              <PageFields value={v.page} onChange={(page) => set({ page })} />
              <Text size="sm" fw={600} mt="sm">
                Letterhead images, if you have them
              </Text>
              <Table>
                <Table.Tbody>
                  {IMAGES.map(([slot, label]) => (
                    <Table.Tr key={slot}>
                      <Table.Td>{label}</Table.Td>
                      <Table.Td c="dimmed">
                        {images[slot]?.split(/[\\/]/).at(-1) ?? "None"}
                      </Table.Td>
                      <Table.Td ta="right">
                        <Button
                          size="compact-sm"
                          variant="light"
                          aria-label={`Choose the ${label.toLowerCase()}`}
                          onClick={async () => {
                            const path = await pickImage();
                            if (path) setImages((o) => ({ ...o, [slot]: path }));
                          }}
                        >
                          Choose
                        </Button>
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </>
          )}
          <Problem text={error} />
          <Group justify="space-between" mt="md">
            <Button
              variant="default"
              disabled={busy}
              onClick={() => (step === 0 ? onBack() : setStep(step - 1))}
            >
              Back
            </Button>
            <Button type="submit" loading={busy}>
              {last ? "Finish setup" : "Next"}
            </Button>
          </Group>
        </Stack>
      </form>
    </Container>
  );
}

/** Adds to the list above it, so it stays out of the wizard's own form check. */
function NewFund({ onAdd }: { onAdd: (f: FundInput) => void }) {
  const [v, setV] = useState<FundInput | null>(null);
  const start = { code: "", name: "", role: null, restricted: false };
  if (!v)
    return (
      <Button variant="light" style={{ alignSelf: "flex-start" }} onClick={() => setV(start)}>
        Add another fund
      </Button>
    );
  return (
    <Card withBorder>
      <Stack gap="xs">
        <FundFields value={v} onChange={setV} />
        <Group justify="flex-end" gap="xs">
          <Button variant="default" size="xs" onClick={() => setV(null)}>
            Don't add
          </Button>
          <Button
            size="xs"
            disabled={!v.name.trim() || !v.code.trim()}
            onClick={() => {
              onAdd(v);
              setV(null);
            }}
          >
            Add this fund
          </Button>
        </Group>
      </Stack>
    </Card>
  );
}
