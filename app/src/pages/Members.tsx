// SPDX-License-Identifier: GPL-3.0-or-later
// Everyone on record, and whether they have paid.

import { Button, Table, TextInput } from "@mantine/core";
import { useState } from "react";
import type { Member } from "../api";
import { Chip, Empty, Loaded, Money, PageTitle, Panel } from "../ui";
import { standing, useMembers, useSessions, YEARS } from "./Enrollment";
import { ExportModal, MemberModal } from "./EnrollmentForms";

export function Members({ find }: { find: string }) {
  const members = useMembers();
  const sessions = useSessions();
  const [exporting, setExporting] = useState(false);
  const [filter, setFilter] = useState(find);
  const [editing, setEditing] = useState<Member | "new" | null>(null);
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (m: Member) => {
    const text = [m.name, m.studentId, YEARS[m.yearLevel ?? ""], m.track, standing(m)[0]]
      .join(" ")
      .toLowerCase();
    return words.every((w) => text.includes(w));
  };
  return (
    <>
      <PageTitle title="Members">
        <Button
          variant="default"
          disabled={!sessions.data?.some((s) => s.members > 0)}
          onClick={() => setExporting(true)}
        >
          Export members
        </Button>
        <Button onClick={() => setEditing("new")}>Add a member</Button>
      </PageTitle>
      <TextInput
        mb="sm"
        placeholder="Find by name, student ID, year or status"
        aria-label="Find members"
        value={filter}
        onChange={(e) => setFilter(e.currentTarget.value)}
      />
      <Loaded query={members}>
        {(all) => {
          const rows = all.filter(matches);
          return (
            <Panel title="Members" note={`${rows.length} of ${all.length}`}>
              <Table>
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Student ID</Table.Th>
                    <Table.Th>Name</Table.Th>
                    <Table.Th>Year</Table.Th>
                    <Table.Th>Track</Table.Th>
                    <Table.Th>Status</Table.Th>
                    <Table.Th ta="right">Still owed</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {rows.length === 0 && (
                    <Empty columns={7}>
                      {all.length ? "No member matches." : "No member yet."}
                    </Empty>
                  )}
                  {rows.map((m) => {
                    const [label, tone] = standing(m);
                    return (
                      <Table.Tr key={m.id}>
                        <Table.Td className="num">{m.studentId}</Table.Td>
                        <Table.Td>{m.name}</Table.Td>
                        <Table.Td>{YEARS[m.yearLevel ?? ""]}</Table.Td>
                        <Table.Td>{m.track}</Table.Td>
                        <Table.Td>
                          <Chip tone={tone}>{label}</Chip>
                        </Table.Td>
                        <Table.Td ta="right">
                          {m.paid ? <Money value={(m.charged ?? 0) - m.paid} /> : null}
                        </Table.Td>
                        <Table.Td ta="right">
                          <Button
                            size="compact-xs"
                            variant="subtle"
                            aria-label={`Edit ${m.name}`}
                            onClick={() => setEditing(m)}
                          >
                            Edit
                          </Button>
                        </Table.Td>
                      </Table.Tr>
                    );
                  })}
                </Table.Tbody>
              </Table>
            </Panel>
          );
        }}
      </Loaded>
      {editing && (
        <MemberModal
          edit={editing === "new" ? null : editing}
          year="1"
          onClose={() => setEditing(null)}
        />
      )}
      {exporting && (
        <ExportModal
          sessions={sessions.data ?? []}
          session={null}
          onClose={() => setExporting(false)}
        />
      )}
    </>
  );
}
