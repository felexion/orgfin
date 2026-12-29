// SPDX-License-Identifier: GPL-3.0-or-later
// Whether a newer OrgFin is out, what it changes, and installing it.

import { Button, Checkbox, Group, Modal, Progress, Stack, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type Update, type UpdateProgress } from "../api";
import { Panel, Problem, showDate, useAction } from "../ui";
import { useSessions } from "./Enrollment";
import { Blocks, parse } from "./manual";

const DOWNLOADS = "https://github.com/felexion/orgfin/releases";
const CHOICE = "orgfin.updates";

/** On, unless it was turned off on this computer. */
const looks = () => localStorage.getItem(CHOICE) !== "off";

/** One answer for the notice and the Help page. It is asked for once, after
 * signing in, and never again by itself: every saved form refreshes the other
 * queries, and none may wait for the internet. Without it nothing is said. */
const useUpdate = () =>
  useQuery({
    queryKey: ["update"],
    queryFn: api.checkUpdates,
    enabled: looks,
    staleTime: "static",
    retryOnMount: false,
  });

/** Says on every page that a newer version is out, but not while money is being
 * collected. */
export function UpdateBar({
  hasPassphrase,
  go,
  onLater,
}: {
  hasPassphrase: boolean;
  go: Go;
  onLater: () => void;
}) {
  const update = useUpdate().data;
  const sessions = useSessions().data;
  const [reading, setReading] = useState(false);
  const { run } = useAction();
  if (!looks() || !update?.newer || !sessions || sessions.some((s) => s.state !== "ended"))
    return null;
  return (
    <div className="closed" role="status">
      <span>
        <b>OrgFin {update.latest} is out.</b>{" "}
        {update.canInstall && !hasPassphrase
          ? "Set a backup passphrase first, because OrgFin backs up the books before it updates."
          : "See what changed, then install it when you are ready."}
      </span>
      <Group gap="xs">
        <Button size="compact-sm" variant="default" onClick={onLater}>
          Not now
        </Button>
        {!update.canInstall ? (
          <Button size="compact-sm" onClick={() => run(() => api.openWeb(DOWNLOADS))}>
            Open the download page
          </Button>
        ) : hasPassphrase ? (
          <Button size="compact-sm" onClick={() => setReading(true)}>
            See what changed
          </Button>
        ) : (
          <Button size="compact-sm" onClick={() => go("backup")}>
            Set the passphrase
          </Button>
        )}
      </Group>
      {reading && <Install update={update} onClose={() => setReading(false)} />}
    </div>
  );
}

/** On the Help page. */
export function Updates({
  version,
  hasPassphrase,
  go,
}: {
  version: string;
  hasPassphrase: boolean;
  go: Go;
}) {
  const update = useUpdate();
  const found = update.data;
  const [asked, setAsked] = useState(false);
  const [auto, setAuto] = useState(looks);
  const [installing, setInstalling] = useState(false);
  const { busy, error, run } = useAction();
  return (
    <Panel
      title={`OrgFin ${version}`}
      note={
        <Button
          size="xs"
          variant="default"
          loading={busy}
          onClick={() =>
            run(async () => {
              setAsked(true);
              await update.refetch({ throwOnError: true });
            })
          }
        >
          Check for updates
        </Button>
      }
      pad
    >
      <Stack gap="sm" align="flex-start" aria-live="polite">
        <Problem text={error} />
        {asked && !busy && found && !found.latest && (
          <Text size="sm">No version is published yet, so there is nothing to update to.</Text>
        )}
        {found?.latest && !found.newer && (
          <Text size="sm">
            You have the newest version. The latest published is {found.latest}.
          </Text>
        )}
        {found?.newer && (
          <>
            <Text size="sm">
              <b>OrgFin {found.latest}</b> was published on {showDate(found.publishedOn)}.
            </Text>
            {!(found.canInstall && hasPassphrase) && <Changes notes={found.notes} />}
            <Group gap="sm">
              {found.canInstall && hasPassphrase && (
                <Button size="xs" onClick={() => setInstalling(true)}>
                  See what changed
                </Button>
              )}
              {found.canInstall && !hasPassphrase && (
                <Button size="xs" onClick={() => go("backup")}>
                  Set the backup passphrase
                </Button>
              )}
              <Button
                size="xs"
                variant={found.canInstall ? "default" : "filled"}
                onClick={() => run(() => api.openWeb(DOWNLOADS))}
              >
                Open the download page
              </Button>
              <Text size="xs" c="dimmed">
                {!found.canInstall
                  ? "Save a backup before you install it."
                  : !hasPassphrase
                    ? "OrgFin backs up the books before it installs an update, so it needs a passphrase first."
                    : "You can also stay on this version."}
              </Text>
            </Group>
          </>
        )}
        <Checkbox
          size="sm"
          label="Look for a new version when I sign in"
          description="OrgFin asks GitHub for the newest version and sends nothing about your organization. It never installs one without asking."
          checked={auto}
          onChange={(e) => {
            const on = e.currentTarget.checked;
            localStorage.setItem(CHOICE, on ? "on" : "off");
            setAuto(on);
          }}
        />
      </Stack>
      {installing && found && <Install update={found} onClose={() => setInstalling(false)} />}
    </Panel>
  );
}

/** The release notes, which are that version's part of CHANGELOG.md. */
function Changes({ notes }: { notes: string }) {
  const { error, run } = useAction();
  if (!notes) return null;
  return (
    <div className="changes">
      <Blocks blocks={parse(notes)} follow={(url) => run(() => api.openWeb(url))} />
      <Problem text={error} />
    </div>
  );
}

const MB = 1024 * 1024;

/** What changed, and one button to install it. OrgFin closes at the end, so this
 * never sees the update succeed. */
function Install({
  update: { latest, notes, publishedOn },
  onClose,
}: {
  update: Update;
  onClose: () => void;
}) {
  const version = latest ?? "";
  const [got, setGot] = useState<UpdateProgress | null>(null);
  const { busy, error, run } = useAction();
  const part = got?.total ? Math.min(100, (got.received / got.total) * 100) : 0;
  return (
    <Modal
      opened
      onClose={() => !busy && onClose()}
      title={<Text fw={600}>OrgFin {version}</Text>}
      size="lg"
      closeOnClickOutside={false}
      withCloseButton={!busy}
    >
      <Stack gap="sm">
        <Text size="sm" c="dimmed">
          Published on {showDate(publishedOn)}. This is what changed.
        </Text>
        <Changes notes={notes} />
        <Text size="sm">
          OrgFin downloads the update from GitHub and backs up the books. Then it closes, installs
          the update and opens again. Sign in as before.
        </Text>
        <Text size="sm" c="dimmed">
          An older version may not be able to open the books afterwards.
        </Text>
        {busy && (
          <>
            <Progress value={part} aria-label="Download" animated={part >= 100} />
            <Text size="sm" aria-live="polite">
              {part >= 100
                ? "Backing up and installing. Don't turn off the computer."
                : `Downloading, ${((got?.received ?? 0) / MB).toFixed(1)} MB${
                    got?.total ? ` of ${(got.total / MB).toFixed(1)} MB` : ""
                  }`}
            </Text>
          </>
        )}
        <Problem text={error} />
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={onClose} disabled={busy}>
            Not now
          </Button>
          <Button
            loading={busy}
            onClick={() =>
              run(async () => {
                setGot(null);
                await api.installUpdate(version, setGot);
              })
            }
          >
            Back up and install
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
