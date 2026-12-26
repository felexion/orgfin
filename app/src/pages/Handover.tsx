// SPDX-License-Identifier: GPL-3.0-or-later
// After a turnover: what makes the books belong to the new Treasurer.

import { Button, Group, Stack, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { api } from "../api";
import { Chip, done, Panel, Problem, showDate, today, useAction } from "../ui";
import { PassphraseModal, saveBackup } from "./Backup";
import { DocumentButtons } from "./Documents";
import { LoginModal } from "./Settings";

export function HandoverPanel({
  username,
  hasPassphrase,
}: {
  username: string;
  hasPassphrase: boolean;
}) {
  const h = useQuery({ queryKey: ["handover"], queryFn: api.handover }).data;
  const [dialog, setDialog] = useState<"passphrase" | "login" | null>(null);
  const { busy, error, run } = useAction();
  if (!h || h.finishedOn) return null;
  const close = () => setDialog(null);
  const all = h.passphrase && h.signIn && h.backup;
  return (
    <Panel
      title={h.to ? `Hand the books over to ${h.to}` : "Hand the books over"}
      note={`Turnover of ${showDate(h.date)}`}
    >
      <div className="checks">
        <Step
          title="Print the Turnover Report and sign it"
          text="Both Treasurers, the Auditor and the Adviser sign. Each Treasurer keeps a copy."
        >
          <DocumentButtons
            id={h.report.documentId}
            number={h.report.number}
            what="turnover report"
            small
          />
        </Step>
        <Step
          is={h.passphrase}
          title="Set a new backup passphrase"
          text="The new Treasurer sets it, and gives the new recovery sheet to the Adviser."
        >
          <Button size="compact-sm" variant="default" onClick={() => setDialog("passphrase")}>
            Change the passphrase
          </Button>
        </Step>
        <Step
          is={h.signIn}
          title="Set the new Treasurer's sign-in"
          text="After this, the old username and password no longer open these books."
        >
          <Button size="compact-sm" variant="default" onClick={() => setDialog("login")}>
            Change the sign-in
          </Button>
        </Step>
        <Step
          is={h.backup}
          title="Save a backup file for the new Treasurer"
          text="It holds everything, also the old semesters. It opens with the passphrase set above."
        >
          <Button
            size="compact-sm"
            variant="default"
            disabled={!hasPassphrase || busy}
            onClick={() =>
              run(async () => {
                const path = await saveBackup();
                if (path) done(`Backup saved: ${path}`);
              })
            }
          >
            Save the backup
          </Button>
        </Step>
      </div>
      <Stack p="md" gap="sm">
        <Text size="sm" c="dimmed">
          If the new Treasurer has another computer, they install OrgFin there, create their own
          sign-in and restore this backup. The old Treasurer then deletes their own copies.
        </Text>
        <Problem text={error} />
        <Group>
          <Button
            variant={all ? "filled" : "default"}
            disabled={busy}
            onClick={() => run(() => api.finishTurnover(today()))}
          >
            The turnover is finished
          </Button>
        </Group>
      </Stack>
      {dialog === "passphrase" && <PassphraseModal replacing={hasPassphrase} onClose={close} />}
      {dialog === "login" && <LoginModal username={username} onClose={close} />}
    </Panel>
  );
}

function Step({
  is,
  title,
  text,
  children,
}: {
  /** Left out when the books can't tell. */
  is?: boolean;
  title: string;
  text: string;
  children: ReactNode;
}) {
  return (
    <div>
      <Chip tone={is === undefined ? undefined : is ? "good" : "warn"}>
        {is === undefined ? "On paper" : is ? "Done" : "To do"}
      </Chip>
      <div style={{ flex: 1 }}>
        <Text size="sm" fw={600}>
          {title}
        </Text>
        <Text size="sm" c="dimmed">
          {text}
        </Text>
      </div>
      {children}
    </div>
  );
}
