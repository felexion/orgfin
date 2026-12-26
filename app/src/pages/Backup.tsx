// SPDX-License-Identifier: GPL-3.0-or-later
import {
  Alert,
  Button,
  Card,
  Checkbox,
  Group,
  List,
  PasswordInput,
  SegmentedControl,
  Stack,
  Text,
  Title,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api } from "../api";
import {
  done,
  FormModal,
  Loaded,
  PageTitle,
  Problem,
  showDate,
  TextField,
  today,
  useAction,
} from "../ui";

const pickSheet = () =>
  save({
    title: "Save the recovery sheet",
    defaultPath: "OrgFin recovery sheet.pdf",
    filters: [{ name: "PDF", extensions: ["pdf"] }],
  });

/** Asks where, and returns where it was saved. */
export async function saveBackup(): Promise<string | null> {
  const path = await save({
    title: "Save a backup",
    defaultPath: await api.backupName(),
    filters: [{ name: "OrgFin backup", extensions: ["orgfin"] }],
  });
  return path ? (await api.createBackup(path)).path : null;
}

export function Backup({ hasPassphrase }: { hasPassphrase: boolean }) {
  const status = useQuery({ queryKey: ["backup"], queryFn: api.backupStatus });
  const [dialog, setDialog] = useState<"passphrase" | "restore" | null>(null);
  const [made, setMade] = useState<string | null>(null);
  const { busy, error, run } = useAction();

  async function backUp() {
    const path = await saveBackup();
    if (path) setMade(path);
  }
  async function reprint() {
    const path = await pickSheet();
    if (path) await api.recoverySheet(path, today());
  }

  return (
    <>
      <PageTitle title="Backup" />
      <Loaded query={status}>
        {(s) => (
          <Stack>
            <Card withBorder>
              <Stack gap="sm" align="flex-start">
                <Title order={4}>Back up the books</Title>
                <Text size="sm">
                  One encrypted file holds everything: the books, the issued DVs, the attached files
                  and the letterhead. Only the backup passphrase opens it.
                </Text>
                <Text size="sm" c={s.lastBackupAt ? undefined : "orange"}>
                  {s.lastBackupAt
                    ? `Last backup: ${showDate(s.lastBackupAt)}`
                    : "No backup has been made yet."}
                </Text>
                <Group gap="xs">
                  <Button disabled={!hasPassphrase} loading={busy} onClick={() => run(backUp)}>
                    Save a backup
                  </Button>
                  <Button
                    variant={hasPassphrase ? "default" : "filled"}
                    disabled={busy}
                    onClick={() => setDialog("passphrase")}
                  >
                    {hasPassphrase ? "Change the passphrase" : "Set the backup passphrase"}
                  </Button>
                  {hasPassphrase && (
                    <Button variant="default" disabled={busy} onClick={() => run(reprint)}>
                      Print the recovery sheet again
                    </Button>
                  )}
                </Group>
                <Problem text={error} />
                {made && (
                  <Alert color="teal" title="Backup saved and checked" w="100%">
                    <Text size="sm">{made}</Text>
                    <Text size="sm" fw={600}>
                      Copy it to a USB drive or another computer. A backup that stays only on this
                      laptop is lost with it.
                    </Text>
                  </Alert>
                )}
              </Stack>
            </Card>
            <Card withBorder>
              <Stack gap="sm" align="flex-start">
                <Title order={4}>Restore from a backup</Title>
                <Text size="sm">
                  Replaces the books on this computer with the ones in a backup. OrgFin first makes
                  a backup of the current books.
                </Text>
                <Button variant="default" onClick={() => setDialog("restore")}>
                  Restore from a backup
                </Button>
              </Stack>
            </Card>
            <Card withBorder>
              <Stack gap="xs" align="flex-start">
                <Title order={4}>Automatic backups</Title>
                <Text size="sm">
                  Made when an enrollment session ends, before every restore and before a new
                  version changes the books. The last 10 are kept on this computer.
                </Text>
                {s.automatic.length > 0 && (
                  <List size="sm">
                    {s.automatic.map((f) => (
                      <List.Item key={f}>{f}</List.Item>
                    ))}
                  </List>
                )}
                <Button
                  variant="subtle"
                  size="compact-sm"
                  onClick={() => run(() => api.openBackupFolder())}
                >
                  Open the folder
                </Button>
              </Stack>
            </Card>
          </Stack>
        )}
      </Loaded>
      {dialog === "passphrase" && (
        <PassphraseModal replacing={hasPassphrase} onClose={() => setDialog(null)} />
      )}
      {dialog === "restore" && <RestoreModal onClose={() => setDialog(null)} />}
    </>
  );
}

export function PassphraseModal({
  replacing,
  onClose,
}: {
  replacing: boolean;
  onClose: () => void;
}) {
  const suggestion = useQuery({
    queryKey: ["suggested passphrase"],
    queryFn: api.suggestPassphrase,
    // One suggestion for as long as the dialog is open, then forgotten.
    staleTime: "static",
    gcTime: 0,
  });
  const [way, setWay] = useState("made");
  const [typed, setTyped] = useState("");
  const [again, setAgain] = useState("");
  const [understood, setUnderstood] = useState(false);
  const own = way === "own";
  return (
    <FormModal
      title={replacing ? "Change the backup passphrase" : "Set the backup passphrase"}
      submit="Save the recovery sheet"
      size="lg"
      disabled={!understood || (!own && !suggestion.data)}
      onClose={onClose}
      onSubmit={async () => {
        if (own && typed !== again) throw new Error("The two passphrases are not the same.");
        const passphrase = own ? typed : (suggestion.data ?? "");
        const sheet = await pickSheet();
        if (!sheet) return false;
        await api.setPassphrase(passphrase, sheet, today());
        done("Passphrase set. Print the sheet and give it to the Adviser.");
      }}
    >
      <Text size="sm">
        The passphrase locks every backup. This computer remembers it, so you won't type it each
        time. The printed recovery sheet is what opens a backup on another computer.
      </Text>
      <SegmentedControl
        value={way}
        onChange={setWay}
        data={[
          { value: "made", label: "Use a strong one made for me" },
          { value: "own", label: "Type my own" },
        ]}
      />
      {own ? (
        <Group grow>
          <PasswordInput
            label="Passphrase"
            description="At least 12 characters"
            required
            value={typed}
            onChange={(e) => setTyped(e.currentTarget.value)}
          />
          <PasswordInput
            label="Type it again"
            description="Exactly the same"
            required
            value={again}
            onChange={(e) => setAgain(e.currentTarget.value)}
          />
        </Group>
      ) : (
        <Text ff="monospace" fz="lg" ta="center" py="xs">
          {suggestion.data}
        </Text>
      )}
      {replacing && (
        <Text size="sm">
          Backups made before this change still open only with the old passphrase. Keep the old
          sheet with them.
        </Text>
      )}
      <Checkbox
        label="I understand that if this passphrase is lost, nobody can open the backups. I will print the sheet and give it to the Adviser, sealed."
        checked={understood}
        onChange={(e) => setUnderstood(e.currentTarget.checked)}
      />
    </FormModal>
  );
}

export function RestoreModal({ onClose }: { onClose: () => void }) {
  const [path, setPath] = useState("");
  const [passphrase, setPassphrase] = useState("");
  return (
    <FormModal
      title="Restore from a backup"
      submit="Restore"
      size="lg"
      danger
      disabled={!path}
      onClose={onClose}
      onSubmit={async () => {
        const r = await api.restoreBackup(path, passphrase);
        done(`Restored ${r.organization || "the books"} as of ${showDate(r.createdAt)}.`);
      }}
    >
      <Text size="sm">
        The backup is opened and checked first. If anything is wrong with it, the books on this
        computer stay as they are.
      </Text>
      <Group align="flex-end" wrap="nowrap">
        <TextField
          label="Backup file"
          placeholder="Choose a .orgfin file"
          readOnly
          style={{ flex: 1 }}
          value={path}
          onChange={setPath}
        />
        <Button
          variant="default"
          onClick={async () => {
            const picked = await open({
              title: "Choose a backup",
              filters: [{ name: "OrgFin backup", extensions: ["orgfin"] }],
            });
            if (picked) setPath(picked);
          }}
        >
          Choose
        </Button>
      </Group>
      <TextField
        label="Passphrase of that backup"
        description="From the recovery sheet: capital letters, digits and dashes count"
        required
        value={passphrase}
        onChange={setPassphrase}
        styles={{ input: { fontFamily: "monospace" } }}
      />
    </FormModal>
  );
}
