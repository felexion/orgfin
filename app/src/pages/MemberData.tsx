// SPDX-License-Identifier: GPL-3.0-or-later
// What members can ask for under RA 10173: a copy of their data, and its
// removal once the organization no longer needs it.

import {
  Alert,
  Button,
  Group,
  NumberInput,
  SegmentedControl,
  Stack,
  Table,
  Text,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api, type Organization } from "../api";
import {
  done,
  FormModal,
  Loaded,
  message,
  Panel,
  Problem,
  showDate,
  TextField,
  today,
  useAction,
} from "../ui";
import { PaperModal } from "./Papers";

export function MemberDataModal({
  member: m,
  onClose,
}: {
  member: { id: number; name: string };
  onClose: () => void;
}) {
  const [format, setFormat] = useState<"xlsx" | "pdf">("pdf");
  const [removing, setRemoving] = useState(false);
  const day = today();
  const removal = useQuery({
    queryKey: ["removal", m.id, day],
    queryFn: () => api.checkRemoval(m.id, day),
  });
  if (removing) return <RemoveModal member={m} onClose={onClose} />;
  return (
    <FormModal
      title={`Data of ${m.name}`}
      submit="Choose where to save"
      onClose={onClose}
      onSubmit={async () => {
        const path = await save({
          title: "Save the member's data",
          defaultPath: `Member data ${m.name} ${day}.${format}`,
          filters: [
            format === "xlsx"
              ? { name: "Excel workbook", extensions: ["xlsx"] }
              : { name: "PDF", extensions: ["pdf"] },
          ],
        });
        if (!path) return false;
        done(`${await api.exportMember(m.id, format, path, day)} saved.`);
      }}
    >
      <Text size="sm">
        A copy of everything recorded about this member, for when they ask for it: details,
        enrollments, payments, fines, notes and clearances.
      </Text>
      <SegmentedControl
        aria-label="File type"
        data={[
          { value: "pdf", label: "PDF" },
          { value: "xlsx", label: "Excel" },
        ]}
        value={format}
        onChange={(v) => setFormat(v as "xlsx" | "pdf")}
      />
      <Text size="xs" c="dimmed">
        Give it only to {m.name}, and check that it is really them who asks.
      </Text>
      <Panel title="Removing their details" pad>
        <Loaded query={removal}>
          {(r) => (
            <Stack gap="xs" align="flex-start">
              <Text size="sm">
                Last record: {showDate(r.lastRecord)}.{" "}
                {r.blocked ?? "Their details can be removed."}
              </Text>
              {!r.blocked && (
                <Button size="xs" color="red" variant="light" onClick={() => setRemoving(true)}>
                  Remove their details
                </Button>
              )}
            </Stack>
          )}
        </Loaded>
      </Panel>
    </FormModal>
  );
}

function RemoveModal({
  member: m,
  onClose,
}: {
  member: { id: number; name: string };
  onClose: () => void;
}) {
  const [typed, setTyped] = useState("");
  return (
    <FormModal
      title={`Remove the details of ${m.name}`}
      submit="Remove them for good"
      danger
      disabled={typed.trim().toUpperCase() !== "REMOVE"}
      onClose={onClose}
      onSubmit={async () => {
        await api.removeMemberDetails(m.id, today());
        done("The details were removed.");
      }}
    >
      <Alert color="red" title="This can't be undone">
        <Text size="sm">
          The name, student ID and explanations are taken out of the books, and so are the stored
          PDFs of their notes, clearances and statements.
        </Text>
      </Alert>
      <Text size="sm">
        These stay: every amount, date and receipt number, the year level and course of each
        semester without a name, printed papers, attached scans, and reasons that officers typed.
        Backups made before today still have the details until you delete them. OrgFin records that
        you did this, and when.
      </Text>
      <TextField
        label="Type REMOVE to confirm"
        required
        data-autofocus
        value={typed}
        onChange={setTyped}
      />
    </FormModal>
  );
}

/** What the organization tells its members, saved with the other settings. */
export function PrivacyFields({
  value: v,
  onChange,
}: {
  value: Organization;
  onChange: (value: Organization) => void;
}) {
  return (
    <Stack>
      <TextField
        label="Who members ask about their data"
        description="A name or position, and how to reach them. Printed on the notice"
        inputWrapperOrder={["label", "input", "description"]}
        placeholder="The Treasurer, treasurer@example.org"
        value={v.privacyContact ?? ""}
        onChange={(privacyContact) => onChange({ ...v, privacyContact })}
      />
      <NumberInput
        label="Keep members' details for"
        description="Counted from the last semester or record of each member. Decide it with your adviser"
        inputWrapperOrder={["label", "input", "description"]}
        suffix=" years"
        placeholder="Not decided yet"
        min={0}
        max={50}
        allowDecimal={false}
        allowNegative={false}
        value={v.retentionYears ?? ""}
        onChange={(n) => onChange({ ...v, retentionYears: typeof n === "number" ? n : null })}
      />
    </Stack>
  );
}

/** The notice to print, and the members whose details are no longer needed. */
export function PrivacyPanels({ ready }: { ready: boolean }) {
  const day = today();
  const query = useQuery({ queryKey: ["privacy", day], queryFn: () => api.privacy(day) });
  const [printing, setPrinting] = useState(false);
  const [removing, setRemoving] = useState<{ id: number; name: string } | null>(null);
  const { error, run } = useAction();
  return (
    <Stack mt="xl">
      <Panel title="Privacy notice for members" pad>
        <Stack gap="sm" align="flex-start">
          <Text size="sm">
            One page to give to members or post at the enrollment table: what you record, why, who
            sees it, how long you keep it, and what they can ask for under the Data Privacy Act (RA
            10173). It prints the contact and the years saved above.
          </Text>
          <Button variant="default" disabled={!ready} onClick={() => setPrinting(true)}>
            Print the notice
          </Button>
          <Text size="xs" c="dimmed">
            It was written with AI help and is not legal advice. Let someone qualified read it
            before you rely on it.
          </Text>
        </Stack>
      </Panel>
      <Problem text={error} />
      <Loaded query={query}>
        {(p) => (
          <>
            <Panel title="Details that can be removed" note={`${p.due.length} members`}>
              <Table>
                <Table.Tbody>
                  {p.due.length === 0 && (
                    <Table.Tr>
                      <Table.Td c="dimmed">
                        Nobody yet. A former member appears here once the years above have passed
                        and they owe nothing.
                      </Table.Td>
                    </Table.Tr>
                  )}
                  {p.due.map((m) => (
                    <Table.Tr key={m.memberId}>
                      <Table.Td>
                        {m.name}
                        <Text size="xs" c="dimmed">
                          {m.studentId}
                        </Text>
                      </Table.Td>
                      <Table.Td>Last record {showDate(m.lastRecord)}</Table.Td>
                      <Table.Td ta="right">
                        <Button
                          size="compact-xs"
                          color="red"
                          variant="subtle"
                          aria-label={`Remove the details of ${m.name}`}
                          onClick={() => setRemoving({ id: m.memberId, name: m.name })}
                        >
                          Remove
                        </Button>
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Panel>
            {p.removed.length > 0 && (
              <Panel title="Removed" note="newest first">
                <Table>
                  <Table.Tbody>
                    {p.removed.map((r) => (
                      <Table.Tr key={r.memberId}>
                        <Table.Td>Former member, no. {r.memberId}</Table.Td>
                        <Table.Td>
                          {showDate(r.at)}, by {r.by}
                        </Table.Td>
                      </Table.Tr>
                    ))}
                  </Table.Tbody>
                </Table>
                <Group p="sm">
                  <Text size="xs" c="dimmed">
                    Backups made before a removal still have the details. Delete the old ones.
                  </Text>
                  <Button
                    size="compact-xs"
                    variant="subtle"
                    onClick={() => run(api.openBackupFolder)}
                  >
                    Open the backups folder
                  </Button>
                </Group>
              </Panel>
            )}
          </>
        )}
      </Loaded>
      {query.error && <Problem text={message(query.error)} />}
      {removing && <RemoveModal member={removing} onClose={() => setRemoving(null)} />}
      {printing && (
        <PaperModal
          title="Privacy notice for members"
          submit="Make the notice"
          what="notice"
          roles={[]}
          issue={(date) => api.issuePrivacyNotice(date)}
          onClose={() => setPrinting(false)}
        >
          <Text size="sm">
            Make a new one when the contact or the years change. Copies you print can be signed by
            the members who read it.
          </Text>
        </PaperModal>
      )}
    </Stack>
  );
}
