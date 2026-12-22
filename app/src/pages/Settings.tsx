// SPDX-License-Identifier: GPL-3.0-or-later
import { Badge, Button, Group, Select, Stack, Table, Tabs, Text, Title } from "@mantine/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import {
  api,
  type FundInput,
  type ImageSlot,
  type LocationInput,
  type Settings as SettingsData,
  type SettingsInput,
} from "../api";
import {
  done,
  FormModal,
  Loaded,
  PageTitle,
  Problem,
  TextField,
  useAction,
  useSettings,
} from "../ui";
import {
  FundFields,
  LocationFields,
  OfficerFields,
  OrganizationFields,
  PageFields,
} from "./fields";

const PLACES = { bank: "Bank account", cash_on_hand: "Cash on Hand", petty_cash: "Petty Cash" };

export function Settings() {
  const settings = useSettings();
  return (
    <>
      <PageTitle title="Settings" />
      <Loaded query={settings}>{(s) => <SettingsForm settings={s} />}</Loaded>
    </>
  );
}

function SettingsForm({ settings: s }: { settings: SettingsData }) {
  const [v, setV] = useState<SettingsInput>({
    organization: s.organization,
    officers: s.officers.map(({ role, fullName, printedTitle }) => ({
      role,
      fullName,
      printedTitle,
    })),
    page: s.page,
    dvPattern: s.dvPattern,
    dvReset: s.dvReset,
  });
  const [adding, setAdding] = useState<"fund" | "place" | "category" | null>(null);
  const { busy, error, run } = useAction();
  const set = (part: Partial<SettingsInput>) => setV((o) => ({ ...o, ...part }));
  const saveButton = (
    <Stack gap="xs" align="flex-start" mt="lg">
      <Text size="sm" c="dimmed">
        Changes apply to documents issued from now on. DVs already issued keep what they were issued
        with.
      </Text>
      <Button type="submit" loading={busy}>
        Save settings
      </Button>
      <Problem text={error} />
    </Stack>
  );
  return (
    <>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (await run(() => api.saveSettings(v))) done("Settings saved.");
        }}
      >
        <Tabs defaultValue="organization" keepMounted={false}>
          <Tabs.List mb="md">
            <Tabs.Tab value="organization">Organization</Tabs.Tab>
            <Tabs.Tab value="officers">Officers</Tabs.Tab>
            <Tabs.Tab value="documents">Documents</Tabs.Tab>
            <Tabs.Tab value="funds">Funds and places</Tabs.Tab>
          </Tabs.List>
          <Tabs.Panel value="organization" maw={700}>
            <OrganizationFields
              value={v.organization}
              onChange={(organization) => set({ organization })}
            />
            {saveButton}
          </Tabs.Panel>
          <Tabs.Panel value="officers" maw={800}>
            <OfficerFields value={v.officers} onChange={(officers) => set({ officers })} />
            {saveButton}
          </Tabs.Panel>
          <Tabs.Panel value="documents" maw={700}>
            <Stack>
              <PageFields value={v.page} onChange={(page) => set({ page })} />
              <Group align="flex-start" grow>
                <TextField
                  label="DV number"
                  description="{org} short code, {ay} academic year, {yyyy} year, {seq:3} number"
                  inputWrapperOrder={["label", "input", "description"]}
                  required
                  value={v.dvPattern}
                  onChange={(dvPattern) => set({ dvPattern })}
                />
                <Select
                  label="Numbers restart"
                  allowDeselect={false}
                  data={[
                    { value: "academic_year", label: "Every academic year" },
                    { value: "calendar_year", label: "Every calendar year" },
                    { value: "never", label: "Never" },
                  ]}
                  value={v.dvReset}
                  onChange={(r) => r && set({ dvReset: r })}
                />
              </Group>
            </Stack>
            {saveButton}
            <Title order={4} mt="xl" mb="xs">
              Letterhead images
            </Title>
            <Images settings={s} />
          </Tabs.Panel>
          <Tabs.Panel value="funds">
            <Stack>
              <Section title="Funds" add="Add a fund" onAdd={() => setAdding("fund")}>
                {s.funds.map((f) => (
                  <Table.Tr key={f.id}>
                    <Table.Td>
                      {f.name}{" "}
                      {f.restricted && (
                        <Badge size="xs" color="grape" variant="light">
                          Restricted
                        </Badge>
                      )}
                    </Table.Td>
                    <Table.Td c="dimmed">{f.code}</Table.Td>
                  </Table.Tr>
                ))}
              </Section>
              <Section
                title="Where money is kept"
                add="Add a place"
                onAdd={() => setAdding("place")}
              >
                {s.locations.map((l) => (
                  <Table.Tr key={l.id}>
                    <Table.Td>{l.name}</Table.Td>
                    <Table.Td c="dimmed">
                      {[PLACES[l.kind], l.bankName, l.accountRef && `ending ${l.accountRef}`]
                        .filter(Boolean)
                        .join(", ")}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Section>
              <Section
                title="Income categories"
                add="Add a category"
                onAdd={() => setAdding("category")}
              >
                {s.categories.map((c) => (
                  <Table.Tr key={c.id}>
                    <Table.Td>{c.name}</Table.Td>
                  </Table.Tr>
                ))}
              </Section>
            </Stack>
          </Tabs.Panel>
        </Tabs>
      </form>
      {adding === "fund" && <FundModal onClose={() => setAdding(null)} />}
      {adding === "place" && <PlaceModal onClose={() => setAdding(null)} />}
      {adding === "category" && <CategoryModal onClose={() => setAdding(null)} />}
    </>
  );
}

function Section({
  title,
  add,
  onAdd,
  children,
}: {
  title: string;
  add: string;
  onAdd: () => void;
  children: React.ReactNode;
}) {
  return (
    <section>
      <Group justify="space-between" mb={4}>
        <Title order={4}>{title}</Title>
        <Button size="xs" variant="light" onClick={onAdd}>
          {add}
        </Button>
      </Group>
      <Table>
        <Table.Tbody>{children}</Table.Tbody>
      </Table>
    </section>
  );
}

const SLOTS: [ImageSlot, string, string][] = [
  ["logo", "Logo", "Beside the organization's name"],
  ["header", "Header banner", "Across the top, in place of the logo and typed lines"],
  ["footer", "Footer banner", "Across the bottom"],
  ["background", "Background", "Behind the text; use a pale image"],
];

export const pickImage = () =>
  open({
    title: "Choose an image",
    filters: [{ name: "PNG or JPEG image", extensions: ["png", "jpg", "jpeg"] }],
  });

function Images({ settings: s }: { settings: SettingsData }) {
  const { busy, error, run } = useAction();
  const change = (slot: ImageSlot) =>
    run(async () => {
      const path = await pickImage();
      if (path) await api.setImage(slot, path);
    });
  return (
    <Stack gap="xs">
      <Table>
        <Table.Tbody>
          {SLOTS.map(([slot, label, where]) => (
            <Table.Tr key={slot}>
              <Table.Td>
                {label}
                <Text size="xs" c="dimmed">
                  {where}
                </Text>
              </Table.Td>
              <Table.Td c={s.images[slot] ? undefined : "dimmed"}>
                {s.images[slot] ?? "None"}
              </Table.Td>
              <Table.Td ta="right">
                <Button
                  size="compact-sm"
                  variant="light"
                  disabled={busy}
                  aria-label={`Choose the ${label.toLowerCase()}`}
                  onClick={() => change(slot)}
                >
                  Choose
                </Button>
                {s.images[slot] && (
                  <Button
                    size="compact-sm"
                    variant="subtle"
                    color="gray"
                    disabled={busy}
                    aria-label={`Remove the ${label.toLowerCase()}`}
                    onClick={() => run(() => api.setImage(slot, null))}
                  >
                    Remove
                  </Button>
                )}
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      <Problem text={error} />
    </Stack>
  );
}

function FundModal({ onClose }: { onClose: () => void }) {
  const [v, setV] = useState<FundInput>({ code: "", name: "", role: null, restricted: false });
  return (
    <FormModal
      title="Add a fund"
      submit="Add"
      onClose={onClose}
      onSubmit={async () => {
        await api.addFund(v);
        done("Fund added.");
      }}
    >
      <FundFields value={v} onChange={setV} />
    </FormModal>
  );
}

function PlaceModal({ onClose }: { onClose: () => void }) {
  const [v, setV] = useState<LocationInput>({
    kind: "bank",
    name: "",
    bankName: "",
    accountRef: "",
  });
  return (
    <FormModal
      title="Add a place"
      submit="Add"
      onClose={onClose}
      onSubmit={async () => {
        await api.addLocation(v);
        done("Place added.");
      }}
    >
      <LocationFields value={v} onChange={setV} />
    </FormModal>
  );
}

function CategoryModal({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  return (
    <FormModal
      title="Add an income category"
      submit="Add"
      onClose={onClose}
      onSubmit={async () => {
        await api.addCategory(name);
        done("Category added.");
      }}
    >
      <TextField label="Name" required data-autofocus value={name} onChange={setName} />
    </FormModal>
  );
}
