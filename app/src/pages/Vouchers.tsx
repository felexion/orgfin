// SPDX-License-Identifier: GPL-3.0-or-later
// Every Disbursement Voucher of the semester, void ones included.

import { Anchor, Button, Group, Select, Table, Text, TextInput } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { Go } from "../App";
import { api, type Expense, type Voucher } from "../api";
import { php } from "../money";
import {
  Chip,
  Empty,
  FormModal,
  Loaded,
  Money,
  PageTitle,
  Panel,
  showDate,
  type Tone,
  useSettings,
  useSorted,
} from "../ui";
import { DocumentButtons } from "./Documents";
import { IssueModal } from "./ExpenseSteps";

const STATUS: Record<Voucher["status"], [string, Tone?]> = {
  to_sign: ["To sign", "warn"],
  to_release: ["To release", "warn"],
  released: ["Released", "good"],
  void: ["Void", "bad"],
};

const PLACE = Object.keys(STATUS);

export function Vouchers({ go }: { go: Go }) {
  const order = useSorted("vouchers", {
    number: (v: Voucher) => v.number,
    date: (v) => v.date,
    payee: (v) => v.payee,
    amount: (v) => v.total,
    status: (v) => PLACE.indexOf(v.status),
  });
  const list = useQuery({ queryKey: ["vouchers"], queryFn: api.vouchers });
  const settings = useSettings();
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState("all");
  const [picking, setPicking] = useState(false);
  const [issuing, setIssuing] = useState<Expense | null>(null);
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (v: Voucher) => {
    const text = [v.number, v.payee, v.project, `no. ${v.resolution}`, v.date, showDate(v.date)]
      .concat(php(v.total), v.voidReason ?? "")
      .join(" ")
      .toLowerCase();
    return (status === "all" || v.status === status) && words.every((w) => text.includes(w));
  };
  return (
    <>
      <PageTitle title="Disbursement Vouchers">
        <Button onClick={() => setPicking(true)}>Issue a DV</Button>
      </PageTitle>
      <Group mb="sm">
        <TextInput
          style={{ flex: 1 }}
          placeholder="Find by number, payee, project, resolution, date or amount"
          aria-label="Find vouchers"
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
        />
        <Select
          w={160}
          aria-label="Status"
          allowDeselect={false}
          data={[
            { value: "all", label: "Every status" },
            ...Object.entries(STATUS).map(([value, [label]]) => ({ value, label })),
          ]}
          value={status}
          onChange={(v) => v && setStatus(v)}
        />
      </Group>
      <Loaded query={list}>
        {(all) => {
          const rows = order.rows(all.filter(matches));
          return (
            <Panel title="Vouchers" note={`${rows.length} of ${all.length}`}>
              <Table verticalSpacing="sm">
                <Table.Thead>
                  <Table.Tr>
                    {order.head({ number: "DV No.", date: "Date" })}
                    {order.head({ payee: "Payee" })}
                    {order.head({ amount: "Amount" }, { ta: "right" })}
                    {order.head({ status: "Status" })}
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {rows.length === 0 && (
                    <Empty columns={5}>
                      {all.length ? "No voucher matches." : "No DV is issued yet."}
                    </Empty>
                  )}
                  {rows.map((v) => (
                    <Table.Tr key={v.documentId}>
                      <Table.Td>
                        <Anchor
                          component="button"
                          size="sm"
                          ta="left"
                          onClick={() => go("expenses", v.expenseId)}
                        >
                          {v.number}
                        </Anchor>
                        <Text size="xs" c="dimmed">
                          {showDate(v.date)}
                        </Text>
                      </Table.Td>
                      <Table.Td>
                        {v.payee}
                        <Text size="xs" c="dimmed">
                          {v.project}
                          {v.resolution && `, Resolution No. ${v.resolution}`}
                        </Text>
                      </Table.Td>
                      <Table.Td ta="right" td={v.status === "void" ? "line-through" : undefined}>
                        <Money value={v.total} />
                      </Table.Td>
                      <Table.Td>
                        <Chip tone={STATUS[v.status][1]}>{STATUS[v.status][0]}</Chip>
                        {v.status === "void" && (
                          <Text size="xs" c="dimmed">
                            {showDate(v.voidedOn)}: {v.voidReason}
                          </Text>
                        )}
                      </Table.Td>
                      <Table.Td>
                        <DocumentButtons small id={v.documentId} number={v.number} what="DV" />
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Panel>
          );
        }}
      </Loaded>
      {picking && (
        <PickModal
          go={go}
          onClose={() => setPicking(false)}
          onPicked={(x) => {
            setPicking(false);
            setIssuing(x);
          }}
        />
      )}
      {issuing && settings.data && (
        <IssueModal expense={issuing} settings={settings.data} onClose={() => setIssuing(null)} />
      )}
    </>
  );
}

/** Which approved expense the DV is for. */
function PickModal({
  go,
  onClose,
  onPicked,
}: {
  go: Go;
  onClose: () => void;
  onPicked: (x: Expense) => void;
}) {
  const expenses = useQuery({ queryKey: ["expenses"], queryFn: api.expenses });
  const [id, setId] = useState<string | null>(null);
  const ready = (expenses.data ?? []).filter((x) => x.stage === "approved");
  return (
    <FormModal
      title="Issue a DV"
      submit="Continue"
      disabled={!id}
      onClose={onClose}
      onSubmit={async () => {
        const x = await api.expense(Number(id));
        if (x.readiness.blocks.length)
          throw new Error(["This DV can't be issued yet.", ...x.readiness.blocks].join("\n"));
        onPicked(x);
        return false;
      }}
    >
      {expenses.data && ready.length === 0 ? (
        <Text size="sm">
          No approved expense is waiting for a DV.{" "}
          <Anchor component="button" type="button" size="sm" onClick={() => go("expenses")}>
            Prepare an expense first
          </Anchor>
          , with its resolution and funds.
        </Text>
      ) : (
        <Select
          label="Approved expense"
          placeholder="Choose the expense"
          required
          searchable
          data-autofocus
          data={ready.map((x) => ({
            value: String(x.id),
            label: `${x.project}, ${x.payee}, ${php(x.total)}`,
          }))}
          value={id}
          onChange={setId}
        />
      )}
    </FormModal>
  );
}
