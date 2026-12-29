// SPDX-License-Identifier: GPL-3.0-or-later
// Every semester in the books. The current one can be closed, and a closed one
// opened to read and print.

import { Button, Group, Stack, Table, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type SemesterRow } from "../api";
import { php } from "../money";
import {
  Chip,
  Loaded,
  Money,
  PageTitle,
  Panel,
  Problem,
  showDate,
  useAction,
  useClosed,
  useSettings,
} from "../ui";
import { CloseSemester } from "./CloseSemester";
import { DocumentButtons } from "./Documents";
import { HandoverPanel } from "./Handover";

export function Semesters({
  go,
  hasPassphrase,
  username,
}: {
  go: Go;
  hasPassphrase: boolean;
  username: string;
}) {
  const query = useQuery({ queryKey: ["semesters"], queryFn: api.semesters });
  const settings = useSettings().data;
  const [closing, setClosing] = useState<"semester" | "year" | null>(null);
  const { busy, error, run } = useAction();
  const closed = useClosed();
  if (closing && !closed)
    return (
      <CloseSemester
        schoolYear={closing === "year"}
        go={go}
        hasPassphrase={hasPassphrase}
        onCancel={() => setClosing(null)}
      />
    );
  const show = async (id: number | null) => {
    if (await run(() => api.viewSemester(id))) go("overview");
  };
  return (
    <>
      <PageTitle title="Semesters">
        {/* Nothing follows summer in the same school year. */}
        {settings?.semester.term !== "summer" && (
          <Button
            variant={settings?.semester.term === "1" ? "filled" : "default"}
            onClick={() => setClosing("semester")}
          >
            End the semester
          </Button>
        )}
        <Button
          variant={settings?.semester.term === "1" ? "default" : "filled"}
          onClick={() => setClosing("year")}
        >
          End the school year
        </Button>
      </PageTitle>
      <Loaded query={query}>
        {(rows) => (
          <Stack gap="md">
            <Problem text={error} />
            {!closed && <HandoverPanel username={username} hasPassphrase={hasPassphrase} />}
            <Panel title="Semesters in the books" note="newest first">
              <Table>
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Semester</Table.Th>
                    <Table.Th>Status</Table.Th>
                    <Table.Th>Last cash count</Table.Th>
                    <Table.Th ta="right">Moved to the next</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {rows.map((s) => (
                    <Row key={s.id} semester={s} viewing={closed} busy={busy} show={show} />
                  ))}
                </Table.Tbody>
              </Table>
            </Panel>
            <Text size="sm" c="dimmed" maw={760}>
              End a semester when its expenses are liquidated and its collections are deposited. You
              check what is left, count the cash and set up the next semester. End the school year
              instead when the next semester belongs to a new one. What has ended stays here to read
              and print.
            </Text>
          </Stack>
        )}
      </Loaded>
    </>
  );
}

function Row({
  semester: s,
  viewing,
  busy,
  show,
}: {
  semester: SemesterRow;
  viewing: boolean;
  busy: boolean;
  show: (id: number | null) => void;
}) {
  const c = s.closing;
  return (
    <Table.Tr>
      <Table.Td>
        {s.label}
        <Text size="xs" c="dimmed">
          {s.endsOn
            ? `${showDate(s.startsOn)} to ${showDate(s.endsOn)}`
            : `From ${showDate(s.startsOn)}`}
        </Text>
      </Table.Td>
      <Table.Td>
        {c ? <Chip>Closed</Chip> : <Chip tone="good">Current</Chip>}
        {c && (
          <Text size="xs" c="dimmed">
            {showDate(c.date)}, by {c.by}
          </Text>
        )}
        {c?.turnover && (
          <Group gap={4} mt={4}>
            <Text size="xs">Turnover Report</Text>
            <DocumentButtons
              id={c.turnover.documentId}
              number={c.turnover.number}
              what="turnover report"
              small
            />
          </Group>
        )}
      </Table.Td>
      <Table.Td>
        {c?.counts.map((x) => (
          <Text size="sm" key={x.place}>
            {x.place}: {php(x.counted)}
            {x.counted !== x.expected && (
              <Text span size="xs" c="dimmed">
                {" "}
                of {php(x.expected)}. {x.note}
              </Text>
            )}
          </Text>
        ))}
      </Table.Td>
      <Table.Td ta="right">{c && <Money value={c.carried} />}</Table.Td>
      <Table.Td ta="right">
        {c ? (
          <Button
            size="compact-xs"
            variant="default"
            disabled={busy}
            aria-label={`Open ${s.label}`}
            onClick={() => show(s.id)}
          >
            Open
          </Button>
        ) : (
          viewing && (
            <Button
              size="compact-xs"
              variant="default"
              disabled={busy}
              aria-label={`Go back to ${s.label}`}
              onClick={() => show(null)}
            >
              Go back
            </Button>
          )
        )}
      </Table.Td>
    </Table.Tr>
  );
}
