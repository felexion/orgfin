// SPDX-License-Identifier: GPL-3.0-or-later
// Receipt booklets: the numbers in each, and how many are left.

import { Alert, Button, Group, Stack, Table, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type Booklet } from "../api";
import {
  Chip,
  DateField,
  done,
  Empty,
  FormModal,
  Loaded,
  PageTitle,
  Panel,
  Stats,
  showDate,
  TextField,
  today,
  useAction,
  useClosed,
  useSettings,
} from "../ui";

export const useBooklets = () => useQuery({ queryKey: ["booklets"], queryFn: api.booklets });

type Dialog = { act: "edit"; booklet: Booklet | null } | { act: "end"; booklet: Booklet } | "void";

export function Booklets() {
  const query = useBooklets();
  const settings = useSettings().data;
  const closed = useClosed();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const close = () => setDialog(null);
  return (
    <>
      <PageTitle title="Receipt booklets">
        <Button variant="default" onClick={() => setDialog("void")}>
          Record a spoiled receipt
        </Button>
        <Button onClick={() => setDialog({ act: "edit", booklet: null })}>Add a booklet</Button>
      </PageTitle>
      <Loaded query={query}>
        {(all) => (
          <Stack gap="md">
            {all.booklets.length === 0 && (
              <Alert>
                Add each booklet with its first and last number. OrgFin then offers the next number
                wherever a receipt is written, and says when the booklets are nearly used up.
              </Alert>
            )}
            {!closed && all.few && (
              <Alert color="yellow" title="Time to get another booklet">
                {all.left === 0 ? "No receipt is left." : `Only ${all.left} left.`}
              </Alert>
            )}
            {all.booklets.length > 0 && (
              <Stats
                items={[
                  ["Next receipt", all.nextNo ?? "None"],
                  ["Receipts left", all.left],
                  ["In no booklet", all.loose.length],
                ]}
              />
            )}
            <Panel title="Booklets" note="every semester">
              <Table verticalSpacing="sm">
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Numbers</Table.Th>
                    <Table.Th ta="right">Used</Table.Th>
                    <Table.Th ta="right">Left</Table.Th>
                    <Table.Th>Skipped</Table.Th>
                    <Table.Th />
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {all.booklets.length === 0 && (
                    <Empty columns={5}>No booklet is listed yet.</Empty>
                  )}
                  {all.booklets.map((b) => (
                    <Table.Tr key={b.id} style={{ verticalAlign: "top" }}>
                      <Table.Td>
                        <Group gap="xs">
                          <span className="num">
                            {b.firstNo} to {b.lastNo}
                          </span>
                          <State booklet={b} />
                        </Group>
                        <Text size="xs" c="dimmed">
                          {b.finishedOn
                            ? `${showDate(b.startedOn)} to ${showDate(b.finishedOn)}`
                            : `since ${showDate(b.startedOn)}`}
                        </Text>
                      </Table.Td>
                      <Table.Td ta="right">
                        {b.used}
                        {b.spoiled > 0 && (
                          <Text size="xs" c="dimmed">
                            {b.spoiled} spoiled
                          </Text>
                        )}
                      </Table.Td>
                      <Table.Td ta="right">{b.left}</Table.Td>
                      <Table.Td>{b.gaps.join(", ")}</Table.Td>
                      <Table.Td ta="right">
                        {!closed && (
                          <Group gap={0} justify="flex-end">
                            <Button
                              size="compact-xs"
                              variant="subtle"
                              aria-label={`Edit ${b.firstNo} to ${b.lastNo}`}
                              onClick={() => setDialog({ act: "edit", booklet: b })}
                            >
                              Edit
                            </Button>
                            <Button
                              size="compact-xs"
                              variant="subtle"
                              aria-label={`${b.finishedOn ? "Use again" : "Put away"} ${b.firstNo} to ${b.lastNo}`}
                              onClick={() => setDialog({ act: "end", booklet: b })}
                            >
                              {b.finishedOn ? "Use again" : "Put away"}
                            </Button>
                          </Group>
                        )}
                      </Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Panel>
            {all.booklets.length > 0 && all.loose.length > 0 && (
              <Panel title="Receipts in no booklet">
                <Table>
                  <Table.Tbody>
                    {all.loose.slice(0, 50).map((r) => (
                      <Table.Tr key={`${r.receiptNo} ${r.date} ${r.payer}`}>
                        <Table.Td className="num">{r.receiptNo}</Table.Td>
                        <Table.Td>{showDate(r.date)}</Table.Td>
                        <Table.Td>{r.payer || "Spoiled page"}</Table.Td>
                      </Table.Tr>
                    ))}
                    {all.loose.length > 50 && (
                      <Empty columns={3}>and {all.loose.length - 50} more</Empty>
                    )}
                  </Table.Tbody>
                </Table>
              </Panel>
            )}
          </Stack>
        )}
      </Loaded>
      {dialog === "void" && <SpoiledModal next={query.data?.nextNo ?? ""} onClose={close} />}
      {dialog && dialog !== "void" && dialog.act === "edit" && (
        <BookletModal
          booklet={dialog.booklet}
          start={query.data?.booklets.length ? today() : (settings?.semester.startsOn ?? today())}
          onClose={close}
        />
      )}
      {dialog && dialog !== "void" && dialog.act === "end" && (
        <EndModal booklet={dialog.booklet} onClose={close} />
      )}
    </>
  );
}

function State({ booklet: b }: { booklet: Booklet }) {
  if (b.finishedOn) return <Chip>Put away</Chip>;
  if (b.left === 0) return <Chip tone="warn">Used up</Chip>;
  return b.used ? <Chip tone="good">In use</Chip> : <Chip>New</Chip>;
}

function BookletModal({
  booklet: b,
  start,
  onClose,
}: {
  booklet: Booklet | null;
  start: string;
  onClose: () => void;
}) {
  const [first, setFirst] = useState(b?.firstNo ?? "");
  const [last, setLast] = useState(b?.lastNo ?? "");
  const [since, setSince] = useState(b?.startedOn ?? start);
  return (
    <FormModal
      title={b ? "Edit the booklet" : "Add a booklet"}
      submit="Save"
      onClose={onClose}
      extra={b && b.used === 0 ? <RemoveButton booklet={b} onDone={onClose} /> : undefined}
      onSubmit={async () => {
        await api.saveBooklet({
          id: b?.id ?? null,
          firstNo: first,
          lastNo: last,
          startedOn: since,
        });
        done(`Booklet ${first} to ${last} saved.`);
      }}
    >
      <Group grow align="flex-start">
        <TextField
          label="First number"
          placeholder="0001"
          required
          data-autofocus
          value={first}
          onChange={setFirst}
        />
        <TextField
          label="Last number"
          placeholder="0050"
          required
          value={last}
          onChange={setLast}
        />
      </Group>
      <DateField
        label="In use since"
        description="Receipts dated before this day are not counted in it"
        inputWrapperOrder={["label", "input", "description"]}
        required
        value={since}
        onChange={setSince}
      />
      <Text size="sm" c="dimmed">
        Type the numbers as printed, with the zeros in front.
      </Text>
    </FormModal>
  );
}

function RemoveButton({ booklet: b, onDone }: { booklet: Booklet; onDone: () => void }) {
  const { busy, run } = useAction();
  return (
    <Button
      variant="subtle"
      color="red"
      loading={busy}
      onClick={async () => {
        if (await run(() => api.removeBooklet(b.id))) onDone();
      }}
    >
      Remove
    </Button>
  );
}

function EndModal({ booklet: b, onClose }: { booklet: Booklet; onClose: () => void }) {
  const [date, setDate] = useState(today());
  const again = b.finishedOn !== null;
  return (
    <FormModal
      title={`${again ? "Use again" : "Put away"}: ${b.firstNo} to ${b.lastNo}`}
      submit={again ? "Use it again" : "Put it away"}
      onClose={onClose}
      onSubmit={async () => {
        await api.putAwayBooklet(b.id, again ? null : date);
        done(again ? "The booklet is in use again." : "The booklet is put away.");
      }}
    >
      <Text size="sm">
        {again
          ? "OrgFin can offer its next number again."
          : "OrgFin stops offering its numbers, so another booklet may start over from the same ones. Its receipts stay as they are."}
      </Text>
      {!again && <DateField label="Last day in use" required value={date} onChange={setDate} />}
    </FormModal>
  );
}

function SpoiledModal({ next, onClose }: { next: string; onClose: () => void }) {
  const [number, setNumber] = useState(next);
  const [date, setDate] = useState(today());
  return (
    <FormModal
      title="Record a spoiled receipt"
      submit="Record"
      onClose={onClose}
      onSubmit={async () => {
        await api.voidReceipt(null, number, date);
        done(`Receipt ${number} is recorded as spoiled.`);
      }}
    >
      <Text size="sm">
        For a booklet page that was torn or written wrong. Its number is then not reported as
        skipped. Keep the page in the booklet.
      </Text>
      <Group grow align="flex-start">
        <TextField
          label="Receipt number"
          required
          data-autofocus
          value={number}
          onChange={setNumber}
        />
        <DateField label="Date" required value={date} onChange={setDate} />
      </Group>
    </FormModal>
  );
}
