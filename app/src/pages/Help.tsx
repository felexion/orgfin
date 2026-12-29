// SPDX-License-Identifier: GPL-3.0-or-later
// The User Manual, and whether a newer OrgFin is out.

import { Anchor, Button, Group, Modal, Progress, Stack, Text } from "@mantine/core";
import { Fragment, useEffect, useRef, useState } from "react";
import type { Go } from "../App";
import { api, type Update, type UpdateProgress } from "../api";
import { PageTitle, Panel, Problem, showDate, useAction } from "../ui";
import { Licenses } from "./Legal";
import { Blocks, LEGAL, MANUAL, target } from "./manual";

const DOWNLOADS = "https://github.com/felexion/orgfin/releases";
const SITE = "https://felexion.github.io/orgfin/manual/";

export function Help({
  version,
  page,
  hasPassphrase,
  go,
}: {
  version: string;
  page: string | undefined;
  hasPassphrase: boolean;
  go: Go;
}) {
  const [at, setAt] = useState({ slug: page ?? "index", id: "" });
  const { error, run } = useAction();
  const text = useRef<HTMLElement>(null);
  const was = useRef(at);
  const shown = [...MANUAL, ...LEGAL].find((m) => m.slug === at.slug) ?? MANUAL[0];
  useEffect(() => {
    // Opening Help starts at its top; following a link goes to its place.
    if (was.current !== at)
      (at.id ? document.getElementById(at.id) : text.current)?.scrollIntoView({ block: "start" });
    was.current = at;
  }, [at]);
  const follow = (href: string) => {
    const to = target(href);
    if ("url" in to) run(() => api.openWeb(to.url));
    else setAt(to);
  };
  return (
    <>
      <PageTitle title="Help" />
      <Stack gap="md">
        <Updates version={version} hasPassphrase={hasPassphrase} go={go} />
        <Problem text={error} />
        <Text size="sm" c="dimmed">
          This manual is also on the web, at{" "}
          <Anchor component="button" type="button" size="sm" onClick={() => follow(SITE)}>
            felexion.github.io/orgfin
          </Anchor>
          .
        </Text>
        <div className="manual">
          <nav aria-label="Pages of Help">
            {(
              [
                ["User Manual", MANUAL],
                ["Legal", LEGAL],
              ] as const
            ).map(([part, pages]) => (
              <Fragment key={part}>
                <h2>{part}</h2>
                {pages.map((m) => (
                  <button
                    type="button"
                    key={m.slug}
                    aria-current={m === shown ? "page" : undefined}
                    onClick={() => setAt({ slug: m.slug, id: "" })}
                  >
                    {m.title}
                  </button>
                ))}
              </Fragment>
            ))}
          </nav>
          <article ref={text}>
            <h2>{shown?.title}</h2>
            <Blocks blocks={shown?.blocks ?? []} follow={follow} />
            {shown?.slug === "legal/credits" && <Licenses />}
          </article>
        </div>
      </Stack>
    </>
  );
}

function Updates({
  version,
  hasPassphrase,
  go,
}: {
  version: string;
  hasPassphrase: boolean;
  go: Go;
}) {
  const [found, setFound] = useState<Update | null>(null);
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
              setFound(null);
              setFound(await api.checkUpdates());
            })
          }
        >
          Check for updates
        </Button>
      }
      pad
    >
      <Stack gap="sm" align="flex-start" aria-live="polite">
        {!found && !error && (
          <Text size="sm" c="dimmed">
            OrgFin works without the internet. It connects to GitHub only when you click Check for
            updates, and sends nothing about your organization.
          </Text>
        )}
        <Problem text={error} />
        {found && !found.latest && (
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
            {found.notes && (
              <Text size="sm" style={{ whiteSpace: "pre-line", overflowWrap: "anywhere" }}>
                {found.notes}
              </Text>
            )}
            <Group gap="sm">
              {found.canInstall && hasPassphrase && (
                <Button size="xs" onClick={() => setInstalling(true)}>
                  Install it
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
      </Stack>
      {installing && found?.latest && (
        <Install version={found.latest} onClose={() => setInstalling(false)} />
      )}
    </Panel>
  );
}

const MB = 1024 * 1024;

/** OrgFin closes at the end, so this never sees the update succeed. */
function Install({ version, onClose }: { version: string; onClose: () => void }) {
  const [got, setGot] = useState<UpdateProgress | null>(null);
  const { busy, error, run } = useAction();
  const part = got?.total ? Math.min(100, (got.received / got.total) * 100) : 0;
  return (
    <Modal
      opened
      onClose={() => !busy && onClose()}
      title={<Text fw={600}>Install OrgFin {version}</Text>}
      closeOnClickOutside={false}
      withCloseButton={!busy}
    >
      <Stack gap="sm">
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
