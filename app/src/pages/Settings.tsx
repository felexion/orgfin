// SPDX-License-Identifier: GPL-3.0-or-later
import {
  Button,
  ColorInput,
  Group,
  PasswordInput,
  SegmentedControl,
  Select,
  Stack,
  Table,
  Tabs,
  Text,
  Title,
  useComputedColorScheme,
} from "@mantine/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import {
  type Appearance,
  api,
  type FundInput,
  type ImageSlot,
  type Location,
  type LocationInput,
  type Settings as SettingsData,
  type SettingsInput,
} from "../api";
import { php } from "../money";
import { ACCENTS, shades } from "../theme";
import {
  Chip,
  done,
  FormModal,
  Loaded,
  OrgLogo,
  PageTitle,
  Panel,
  Problem,
  TextField,
  useAction,
  useSettings,
} from "../ui";
import { CourseFields, editable, OldTracks, toCourses } from "./Courses";
import {
  FundFields,
  LocationFields,
  OfficerFields,
  OrganizationFields,
  PageFields,
} from "./fields";
import { NewPassword, same } from "./Login";
import { PrivacyFields, PrivacyPanels } from "./MemberData";

const PLACES = { bank: "Bank account", cash_on_hand: "Cash on Hand", petty_cash: "Petty Cash" };

export function Settings({ username, tab }: { username: string; tab: string | undefined }) {
  const settings = useSettings();
  return (
    <>
      <PageTitle title="Settings" />
      <Loaded query={settings}>
        {(s) => <SettingsForm settings={s} username={username} tab={tab} />}
      </Loaded>
    </>
  );
}

function SettingsForm({
  settings: s,
  username,
  tab,
}: {
  settings: SettingsData;
  username: string;
  tab: string | undefined;
}) {
  const [v, setV] = useState<SettingsInput>({
    organization: s.organization,
    officers: s.officers.map(({ role, fullName, printedTitle }) => ({
      role,
      fullName,
      printedTitle,
    })),
    page: s.page,
    numberPattern: s.numberPattern,
    numberReset: s.numberReset,
  });
  const [adding, setAdding] = useState<"fund" | "place" | "category" | "login" | null>(null);
  const { busy, error, run } = useAction();
  const set = (part: Partial<SettingsInput>) => setV((o) => ({ ...o, ...part }));
  const form = (fields: React.ReactNode) => (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        if (await run(() => api.saveSettings(v))) done("Settings saved.");
      }}
    >
      {fields}
      <Stack gap="xs" align="flex-start" mt="lg">
        <Text size="sm" c="dimmed">
          Changes apply to documents issued from now on. Those already issued stay as they are.
        </Text>
        <Button type="submit" loading={busy}>
          Save settings
        </Button>
        <Problem text={error} />
      </Stack>
    </form>
  );
  return (
    <>
      <Tabs defaultValue={tab ?? "organization"} keepMounted={false}>
        <Tabs.List mb="md">
          <Tabs.Tab value="organization">Organization</Tabs.Tab>
          <Tabs.Tab value="courses">Courses</Tabs.Tab>
          <Tabs.Tab value="appearance">Appearance</Tabs.Tab>
          <Tabs.Tab value="officers">Officers</Tabs.Tab>
          <Tabs.Tab value="documents">Documents</Tabs.Tab>
          <Tabs.Tab value="funds">Funds and places</Tabs.Tab>
          <Tabs.Tab value="privacy">Privacy</Tabs.Tab>
          <Tabs.Tab value="login">Sign-in</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="organization" maw={700}>
          {form(
            <OrganizationFields
              value={v.organization}
              onChange={(organization) => set({ organization })}
            />,
          )}
        </Tabs.Panel>
        <Tabs.Panel value="courses" maw={800}>
          {/* Saved ones come back with their ids, so the fields start over. */}
          <Courses key={JSON.stringify(s.courses)} settings={s} />
        </Tabs.Panel>
        <Tabs.Panel value="privacy" maw={700}>
          {form(
            <PrivacyFields
              value={v.organization}
              onChange={(organization) => set({ organization })}
            />,
          )}
          <PrivacyPanels
            ready={!!s.organization.privacyContact && s.organization.retentionYears !== null}
          />
        </Tabs.Panel>
        <Tabs.Panel value="appearance" maw={700}>
          <Looks settings={s} />
        </Tabs.Panel>
        <Tabs.Panel value="login" maw={700}>
          <Panel title="Username and password" pad>
            <Stack align="flex-start">
              <Text size="sm">
                OrgFin asks for them every time it opens. Signed in as <b>{username}</b>.
              </Text>
              <Text size="sm" c="dimmed">
                This locks the screen. The books file itself is not encrypted yet, so keep a
                password on your computer account too. If you forget this password, the backup
                passphrase sets a new one.
              </Text>
              <Button variant="default" onClick={() => setAdding("login")}>
                Change them
              </Button>
            </Stack>
          </Panel>
        </Tabs.Panel>
        <Tabs.Panel value="officers" maw={800}>
          {form(<OfficerFields value={v.officers} onChange={(officers) => set({ officers })} />)}
        </Tabs.Panel>
        <Tabs.Panel value="documents" maw={700}>
          {form(
            <Stack>
              <PageFields value={v.page} onChange={(page) => set({ page })} />
              <Group align="flex-start" grow>
                <TextField
                  label="Document numbers"
                  description="{org} short code, {doc} kind of document, {ay} academic year, {yyyy} year, {seq:3} number"
                  inputWrapperOrder={["label", "input", "description"]}
                  required
                  value={v.numberPattern}
                  onChange={(numberPattern) => set({ numberPattern })}
                />
                <Select
                  label="Numbers restart"
                  allowDeselect={false}
                  data={[
                    { value: "academic_year", label: "Every academic year" },
                    { value: "calendar_year", label: "Every calendar year" },
                    { value: "never", label: "Never" },
                  ]}
                  value={v.numberReset}
                  onChange={(r) => r && set({ numberReset: r })}
                />
              </Group>
              <Text size="sm" c="dimmed">
                One pattern for every document. Each kind keeps its own count: DV for Disbursement
                Vouchers, LR for Liquidation Reports, CRR for Cash Return Receipts, ML for member
                lists, MD for a copy of a member's data and MPN for the privacy notice for members.
              </Text>
            </Stack>,
          )}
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
                    {f.name} {f.restricted && <Chip>Restricted</Chip>}
                  </Table.Td>
                  <Table.Td c="dimmed">{f.code}</Table.Td>
                </Table.Tr>
              ))}
            </Section>
            <Section title="Where money is kept" add="Add a place" onAdd={() => setAdding("place")}>
              {s.locations.map((l) => (
                <PlaceRow key={l.id} place={l} />
              ))}
              {s.closedAccounts.map((l) => (
                <PlaceRow key={l.id} place={l} closed />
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
      {adding === "login" && <LoginModal username={username} onClose={() => setAdding(null)} />}
      {adding === "fund" && <FundModal onClose={() => setAdding(null)} />}
      {adding === "place" && <PlaceModal onClose={() => setAdding(null)} />}
      {adding === "category" && <CategoryModal onClose={() => setAdding(null)} />}
    </>
  );
}

function Courses({ settings: s }: { settings: SettingsData }) {
  const [v, setV] = useState(() => editable(s.courses));
  const { busy, error, run } = useAction();
  return (
    <Stack>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (await run(() => api.saveCourses(toCourses(v)))) done("Courses saved.");
        }}
      >
        <CourseFields value={v} onChange={setV} />
        <Stack gap="xs" align="flex-start" mt="lg">
          <Text size="sm" c="dimmed">
            A new name shows everywhere, except on papers already issued.
          </Text>
          <Button type="submit" loading={busy}>
            Save the courses
          </Button>
          <Problem text={error} />
        </Stack>
      </form>
      <OldTracks courses={s.courses} />
    </Stack>
  );
}

/** Applied at once: what it changes is on screen. */
function Looks({ settings: s }: { settings: SettingsData }) {
  const { busy, error, run } = useAction();
  const dark = useComputedColorScheme("light") === "dark";
  const [custom, setCustom] = useState(s.appearance.accent);
  const change = (part: Partial<Appearance>) =>
    run(() => api.setAppearance({ ...s.appearance, ...part }));
  return (
    <Stack>
      <Panel title="Logo" pad>
        <Group>
          <OrgLogo name={s.organization.name} size={64} />
          <Stack gap={6}>
            <Group gap="xs">
              <Button
                variant="default"
                size="xs"
                disabled={busy}
                onClick={() =>
                  run(async () => {
                    const path = await pickImage();
                    if (path) await api.setImage("logo", path);
                  })
                }
              >
                Upload image
              </Button>
              {s.images.logo && (
                <Button
                  variant="subtle"
                  color="gray"
                  size="xs"
                  disabled={busy}
                  onClick={() => run(() => api.setImage("logo", null))}
                >
                  Remove
                </Button>
              )}
            </Group>
            <Text size="xs" c="dimmed">
              PNG, JPEG or WebP, up to 5 MB. Shown in the sidebar and on printed documents.
            </Text>
          </Stack>
        </Group>
      </Panel>
      <Panel title="Accent color" pad>
        <Stack>
          <Text size="sm" c="dimmed">
            For buttons, highlights and the sidebar. It is adjusted so text on it stays readable.
          </Text>
          <Group>
            {ACCENTS.map(([hex]) => (
              <button
                key={hex}
                type="button"
                className="swatch"
                aria-label={`Accent ${hex}`}
                aria-pressed={hex === s.appearance.accent}
                style={{ background: shades(hex, dark).accent }}
                disabled={busy}
                onClick={() => {
                  setCustom(hex);
                  change({ accent: hex });
                }}
              />
            ))}
            <ColorInput
              aria-label="Your own color"
              w={150}
              format="hex"
              value={custom}
              onChange={setCustom}
              onChangeEnd={(accent) =>
                /^#[0-9a-f]{6}$/i.test(accent) &&
                accent.toLowerCase() !== s.appearance.accent &&
                change({ accent })
              }
            />
          </Group>
        </Stack>
      </Panel>
      <Panel title="Theme" pad>
        <SegmentedControl
          aria-label="Theme"
          data={[
            { value: "light", label: "Light" },
            { value: "dark", label: "Dark" },
            { value: "system", label: "Same as the computer" },
          ]}
          value={s.appearance.theme}
          onChange={(theme) => change({ theme: theme as Appearance["theme"] })}
        />
      </Panel>
      <Problem text={error} />
    </Stack>
  );
}

export function LoginModal({ username, onClose }: { username: string; onClose: () => void }) {
  const [current, setCurrent] = useState("");
  const [name, setName] = useState(username);
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  return (
    <FormModal
      title="Change the username and password"
      submit="Change them"
      onClose={onClose}
      onSubmit={async () => {
        same(password, again);
        await api.changeLogin(current, name, password);
        done("Username and password changed.");
      }}
    >
      <PasswordInput
        label="Current password"
        required
        data-autofocus
        value={current}
        onChange={(e) => setCurrent(e.currentTarget.value)}
      />
      <TextField label="Username" required value={name} onChange={setName} />
      <NewPassword password={password} again={again} onPassword={setPassword} onAgain={setAgain} />
    </FormModal>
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
    filters: [{ name: "Picture", extensions: ["png", "jpg", "jpeg", "webp"] }],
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

function PlaceRow({ place: l, closed }: { place: Location; closed?: boolean }) {
  const [act, setAct] = useState<"edit" | "close" | "reopen" | null>(null);
  const button = (label: string, what: typeof act) => (
    <Button
      size="compact-sm"
      variant="light"
      aria-label={`${label} ${l.name}`}
      onClick={() => setAct(what)}
    >
      {label}
    </Button>
  );
  const onClose = () => setAct(null);
  return (
    <Table.Tr>
      <Table.Td c={closed ? "dimmed" : undefined}>
        {l.name} {closed && <Chip>Closed</Chip>}
      </Table.Td>
      <Table.Td c="dimmed">
        {[PLACES[l.kind], l.bankName, l.accountRef && `ending ${l.accountRef}`]
          .filter(Boolean)
          .join(", ")}
      </Table.Td>
      <Table.Td>
        <Group gap="xs" justify="flex-end" wrap="nowrap">
          {button("Rename", "edit")}
          {l.kind === "bank" &&
            (closed ? button("Reopen", "reopen") : button("Close account", "close"))}
        </Group>
        {act === "edit" && <EditPlaceModal place={l} onClose={onClose} />}
        {act === "close" && <CloseAccountModal place={l} onClose={onClose} />}
        {act === "reopen" && (
          <FormModal
            title={`Reopen ${l.name}`}
            submit="Reopen it"
            onClose={onClose}
            onSubmit={async () => {
              await api.closeAccount(l.id, false);
              done(`${l.name} is open again.`);
            }}
          >
            <Text size="sm">Deposits, withdrawals and other entries can use it again.</Text>
          </FormModal>
        )}
      </Table.Td>
    </Table.Tr>
  );
}

function EditPlaceModal({ place, onClose }: { place: Location; onClose: () => void }) {
  const [v, setV] = useState<LocationInput>({
    kind: place.kind,
    name: place.name,
    bankName: place.bankName,
    accountRef: place.accountRef,
  });
  return (
    <FormModal
      title={`Rename ${place.name}`}
      submit="Save"
      onClose={onClose}
      onSubmit={async () => {
        await api.editLocation(place.id, v);
        done("Place saved.");
      }}
    >
      <Text size="sm">
        The new name shows everywhere, also in reports for past dates. Papers already issued keep
        the old one.
      </Text>
      {place.kind === "bank" && (
        <Text size="sm">
          Moving to another bank? Add the new account as a place of its own, so the old one keeps
          its entries.
        </Text>
      )}
      <LocationFields value={v} onChange={setV} kindFixed />
    </FormModal>
  );
}

function CloseAccountModal({ place, onClose }: { place: Location; onClose: () => void }) {
  const holds = place.balance !== 0;
  return (
    <FormModal
      title={`Close ${place.name}`}
      submit={holds ? undefined : "Close the account"}
      onClose={onClose}
      onSubmit={async () => {
        await api.closeAccount(place.id, true);
        done(`${place.name} is closed.`);
      }}
    >
      {holds ? (
        <Text size="sm">
          The books still show {php(place.balance)} in {place.name}. First record any last interest
          or charge on the Cash and passbook page. Then move the rest with{" "}
          <b>Deposit or withdraw</b> on the Income and deposits page.
        </Text>
      ) : (
        <Text size="sm">
          {place.name} will no longer be offered, and nothing more can be recorded in it. Its old
          entries stay in the books and the reports. You can reopen it here.
        </Text>
      )}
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
