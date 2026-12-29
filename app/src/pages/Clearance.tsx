// SPDX-License-Identifier: GPL-3.0-or-later
// Who owes nothing, who still owes what, and the paper for each.

import { Button, Group, SegmentedControl, Stack, Table, Text, TextInput } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useDeferredValue, useState } from "react";
import { api, type Standing } from "../api";
import { php, sum } from "../money";
import {
  Chip,
  CourseFilter,
  DateField,
  done,
  Empty,
  FormModal,
  Loaded,
  later,
  Money,
  PageTitle,
  Panel,
  Stats,
  showDate,
  TextField,
  today,
  useSorted,
} from "../ui";
import { MEMBER_ORDER, matching } from "./attendance";
import { DocumentButtons } from "./Documents";
import { FIRST_ROWS } from "./Fines";
import { useBox, useOfficer, yearOf } from "./NotesForms";
import { BalancesModal, PaperModal } from "./Papers";

type Debt = Standing["debts"][number];

export function Clearance() {
  const query = useQuery({ queryKey: ["standings"], queryFn: api.standings });
  const [printing, setPrinting] = useState(false);
  return (
    <>
      <PageTitle title="Clearance">
        <Button
          variant="default"
          disabled={!query.data?.some((s) => s.owed > 0)}
          onClick={() => setPrinting(true)}
        >
          Print all balances
        </Button>
      </PageTitle>
      <Loaded query={query}>{(rows) => <Home all={rows} />}</Loaded>
      {printing && <BalancesModal scope="all" onClose={() => setPrinting(false)} />}
    </>
  );
}

const Balance = ({ standing: s }: { standing: Standing }) =>
  s.owed > 0 ? <Chip tone="bad">Owes</Chip> : <Chip tone="good">Cleared</Chip>;

function Home({ all }: { all: Standing[] }) {
  const [typed, setTyped] = useState("");
  const [which, setWhich] = useState("all");
  const [course, setCourse] = useState("");
  const order = useSorted("clearance", { ...MEMBER_ORDER, owed: (s: Standing) => s.owed });
  const [more, setMore] = useState(false);
  // Kept as it was when opened, so the paper stays on screen once made.
  const [seeing, setSeeing] = useState<Standing | null>(null);
  const [paying, setPaying] = useState<{ who: Standing; debt: Debt } | null>(null);
  const filter = useDeferredValue(typed);
  const owing = all.filter((s) => s.owed > 0);
  const rows = order.rows(
    matching(all, filter).filter(
      (s) =>
        (which === "all" || s.owed > 0 === (which === "owing")) && (!course || s.course === course),
    ),
  );
  const listed = more ? rows : rows.slice(0, FIRST_ROWS);
  return (
    <Stack gap="md">
      <Stats
        items={[
          ["Cleared", all.length - owing.length],
          ["Still owe", owing.length],
          ["Total owed", php(sum(owing.map((s) => s.owed)))],
        ]}
      />
      <Group wrap="nowrap">
        <TextInput
          style={{ flex: 1 }}
          placeholder="Find by name, student ID, course or year"
          aria-label="Find members"
          value={typed}
          onChange={(e) => setTyped(e.currentTarget.value)}
        />
        <CourseFilter value={course} onChange={setCourse} />
        <SegmentedControl
          aria-label="Which members"
          data={[
            { value: "all", label: "Everyone" },
            { value: "owing", label: "Owes" },
            { value: "cleared", label: "Cleared" },
          ]}
          value={which}
          onChange={setWhich}
        />
      </Group>
      <Panel title="Members" note={`${rows.length} of ${all.length}`}>
        <Table verticalSpacing={6}>
          <Table.Thead>
            <Table.Tr>
              {order.head({ name: "Member", id: "ID", course: "Course", year: "Year" })}
              <Table.Th>Standing</Table.Th>
              <Table.Th>What is owed</Table.Th>
              {order.head({ owed: "Total" }, { ta: "right" })}
              <Table.Th />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {rows.length === 0 && (
              <Empty columns={5}>{all.length ? "No member matches." : "No member yet."}</Empty>
            )}
            {listed.map((s) => (
              <Table.Tr key={s.memberId}>
                <Table.Td>
                  {s.name}
                  <Text size="xs" c="dimmed">
                    {yearOf(s)}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Balance standing={s} />
                  {!s.enrolled && (
                    <Text size="xs" c="dimmed">
                      Not enrolled this semester
                    </Text>
                  )}
                </Table.Td>
                <Table.Td>
                  {s.debts.slice(0, 3).map((d) => (
                    <Text size="sm" key={d.what}>
                      {d.what}
                    </Text>
                  ))}
                  {s.debts.length > 3 && (
                    <Text size="xs" c="dimmed">
                      and {s.debts.length - 3} more
                    </Text>
                  )}
                  {s.clearance && s.owed === 0 && (
                    <Text size="xs" c="dimmed">
                      Clearance printed {showDate(s.clearance.date)}
                    </Text>
                  )}
                </Table.Td>
                <Table.Td ta="right">{s.owed > 0 && <Money value={s.owed} />}</Table.Td>
                <Table.Td ta="right" style={{ whiteSpace: "nowrap" }}>
                  {s.debts
                    .filter((d) => d.enrollmentId !== null)
                    .map((d) => (
                      <Button
                        key={d.enrollmentId}
                        size="compact-xs"
                        mr={6}
                        aria-label={`Collect ${d.what} from ${s.name}`}
                        onClick={() => setPaying({ who: s, debt: d })}
                      >
                        Collect
                      </Button>
                    ))}
                  <Button
                    size="compact-xs"
                    variant="default"
                    aria-label={`${s.owed > 0 ? "Statement" : "Clearance"} of ${s.name}`}
                    onClick={() => setSeeing(s)}
                  >
                    {s.owed > 0 ? "Statement" : "Clearance"}
                  </Button>
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
        {rows.length > FIRST_ROWS && (
          <Button fullWidth variant="subtle" size="xs" onClick={() => setMore(!more)}>
            {more ? `Show only the first ${FIRST_ROWS}` : `Show all ${rows.length}`}
          </Button>
        )}
      </Panel>
      {seeing && <StandingModal standing={seeing} onClose={() => setSeeing(null)} />}
      {paying && <EarlierFeeModal {...paying} onClose={() => setPaying(null)} />}
    </Stack>
  );
}

/** The rest of the fees of a closed semester. This semester's fees are paid in Enrollment. */
function EarlierFeeModal({
  who,
  debt,
  onClose,
}: {
  who: Standing;
  debt: Debt;
  onClose: () => void;
}) {
  const treasurer = useOfficer("treasurer");
  const box = useBox();
  const [receipt, setReceipt] = useState<string | null>(null);
  const [date, setDate] = useState(today());
  const [by, setBy] = useState<string | null>(null);
  const number = receipt ?? box.next ?? "";
  return (
    <FormModal
      title={`Fees of ${who.name}`}
      submit={`Record ${php(debt.amount)}`}
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        await api.collectEarlier({
          enrollmentId: debt.enrollmentId ?? 0,
          amount: debt.amount,
          receiptNo: number,
          date,
          receivedBy: by ?? treasurer,
          sessionId: box.id,
        });
        done(`Receipt ${number}: ${php(debt.amount)} recorded.`);
      }}
    >
      <div className="bill">
        <div className="row total">
          <span>{debt.what}</span>
          <Money value={debt.amount} />
        </div>
      </div>
      <Group grow align="flex-start">
        <TextField
          label="Receipt number"
          required
          data-autofocus
          value={number}
          onChange={setReceipt}
          styles={{ input: { fontFamily: "var(--mono)" } }}
        />
        <DateField label="Date" required value={date} onChange={setDate} />
        <TextField label="Received by" value={by ?? treasurer} onChange={setBy} />
      </Group>
      {box.field}
      <Text size="xs" c="dimmed">
        The cash goes to Cash on Hand and this semester's funds, split like the fee it pays. It is
        paid in full. To undo it, use Income and deposits.
      </Text>
    </FormModal>
  );
}

function StandingModal({ standing: s, onClose }: { standing: Standing; onClose: () => void }) {
  const owes = s.owed > 0;
  const from = s.debts.reduce((d, x) => later(d, x.since), "");
  return (
    <PaperModal
      title={s.name}
      submit={owes ? "Make a Statement of Account" : "Make a Financial Clearance"}
      what={owes ? "statement" : "clearance"}
      roles={["treasurer"]}
      from={later(from, today())}
      issue={(date, people) => api.issueClearance(s.memberId, date, people)}
      onClose={onClose}
    >
      {owes ? (
        <div className="bill">
          {s.debts.map((d) => (
            <div className="row" key={`${d.what}${d.since}`}>
              <div>
                {d.what}
                <Text size="xs" c="dimmed">
                  Since {showDate(d.since)}
                  {d.dueOn && `, promised by ${showDate(d.dueOn)}`}
                </Text>
              </div>
              <Money value={d.amount} />
            </div>
          ))}
          <div className="row total">
            <span>Total</span>
            <Money value={s.owed} />
          </div>
        </div>
      ) : (
        <Text size="sm">
          {s.name} has no unpaid fee, fine or promissory note.
          {!s.enrolled && " They have not enrolled this semester, which is not a debt."}
        </Text>
      )}
      {s.clearance && !owes && (
        <>
          <Text size="sm">
            Already given: <span className="num">{s.clearance.number}</span>,{" "}
            {showDate(s.clearance.date)}.
          </Text>
          <DocumentButtons
            id={s.clearance.documentId}
            number={s.clearance.number}
            what="clearance"
          />
        </>
      )}
    </PaperModal>
  );
}
