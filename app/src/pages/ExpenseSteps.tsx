// SPDX-License-Identifier: GPL-3.0-or-later
// The dialog behind each step of an expense.

import { Alert, Button, Checkbox, Group, Select, Text } from "@mantine/core";
import { useState } from "react";
import type { Go } from "../App";
import { api, type Expense, type InCharge, type Settings } from "../api";
import { php } from "../money";
import { DateField, done, FormModal, Problem, TextField, today, useAction } from "../ui";
import { treasurer } from "./Journal";

interface Props {
  expense: Expense;
  onClose: () => void;
}

const ROLES = {
  treasurer: "Treasurer",
  president: "President",
  adviser: "Adviser",
  auditor: "Auditor",
};

/**
 * Who signs a document, and anyone signing in an officer's place. `people` is
 * what the document needs: empty unless someone stands in.
 */
export function useSigners(settings: Settings, roles: (keyof InCharge)[]) {
  const named = (role: string) => settings.officers.find((o) => o.role === role)?.fullName;
  const missing = roles.filter((r) => !named(r));
  const [open, setOpen] = useState(missing.length > 0);
  const nobody: InCharge = { treasurer: null, president: null, adviser: null, auditor: null };
  const [names, setNames] = useState(nobody);
  const list = roles.map((r) => named(r) || `the ${ROLES[r]}`);
  const fields = (
    <>
      <Text size="sm">
        To be signed by{" "}
        {list.length > 1 ? `${list.slice(0, -1).join(", ")} and ${list.at(-1)}` : list[0]}.
      </Text>
      {missing.length > 0 && (
        <Alert color="yellow">
          No {missing.map((r) => ROLES[r]).join(" or ")} is named in Settings. Add the name there,
          or type who signs for them.
        </Alert>
      )}
      <Checkbox
        label="Someone signs in place of an officer"
        checked={open}
        onChange={(e) => setOpen(e.currentTarget.checked)}
      />
      {open && (
        <Group grow align="flex-start">
          {roles.map((role) => (
            <TextField
              key={role}
              label={`For the ${ROLES[role]}`}
              placeholder="Officer in charge"
              value={names[role] ?? ""}
              onChange={(v) => setNames((o) => ({ ...o, [role]: v }))}
            />
          ))}
        </Group>
      )}
    </>
  );
  return { fields, people: open ? names : nobody };
}

export function IssueModal({ expense: x, settings, onClose }: Props & { settings: Settings }) {
  const [date, setDate] = useState(today());
  const { fields, people } = useSigners(settings, ["treasurer", "president", "adviser"]);
  const preview = useAction();
  return (
    <FormModal
      title="Issue the DV"
      submit="Issue the DV"
      size="lg"
      onClose={onClose}
      extra={
        <Button
          variant="light"
          loading={preview.busy}
          onClick={() => preview.run(() => api.previewDv(x.id, date, people))}
        >
          Preview a draft
        </Button>
      }
      onSubmit={async () => {
        const dv = await api.issueDv(x.id, date, people);
        done(`${dv.number} issued.`);
      }}
    >
      <Text size="sm">
        The DV gets the next number and its {php(x.total)} is locked. After this, a mistake is fixed
        by cancelling the DV and issuing a new one.
      </Text>
      <DateField label="DV date" required w={200} value={date} onChange={setDate} />
      {fields}
      <Problem text={preview.error} />
    </FormModal>
  );
}

export function SignModal({ expense: x, onClose }: Props) {
  const [date, setDate] = useState(today());
  return (
    <FormModal
      title="Record the signatures"
      submit="It is fully signed"
      onClose={onClose}
      onSubmit={() => api.markSigned(x.id, date)}
    >
      <Text size="sm">
        Record this once the Treasurer, President and Adviser have all signed the printed DV.
      </Text>
      <DateField label="Date of the last signature" required value={date} onChange={setDate} />
    </FormModal>
  );
}

export function WithdrawModal({ expense: x, settings, onClose }: Props & { settings: Settings }) {
  const banks = settings.locations.filter((l) => l.kind === "bank");
  const [bank, setBank] = useState<string | null>(banks[0] ? String(banks[0].id) : null);
  const [date, setDate] = useState(today());
  const [slip, setSlip] = useState("");
  return (
    <FormModal
      title={`Withdraw ${php(x.total)}`}
      submit="Record the withdrawal"
      onClose={onClose}
      onSubmit={() => api.withdraw(x.id, Number(bank), date, slip)}
    >
      <Text size="sm">The amount moves from the bank to Cash on Hand until it is released.</Text>
      <Select
        label="Bank account"
        required
        allowDeselect={false}
        data={banks.map((b) => ({ value: String(b.id), label: b.name }))}
        value={bank}
        onChange={setBank}
      />
      <TextField
        label="Withdrawal slip number"
        required
        data-autofocus
        value={slip}
        onChange={setSlip}
      />
      <DateField label="Date withdrawn" required value={date} onChange={setDate} />
    </FormModal>
  );
}

export function ReleaseModal({ expense: x, settings, onClose }: Props & { settings: Settings }) {
  const [date, setDate] = useState(today());
  const { fields, people } = useSigners(settings, ["treasurer"]);
  const paysBack = x.kind !== "standard";
  return (
    <FormModal
      title={`Release ${php(x.total)} to ${x.payeeName}`}
      submit="The cash was handed over"
      onClose={onClose}
      onSubmit={async () => {
        const rer = await api.release(x.id, date, people);
        done(
          rer
            ? `${rer.number} issued. Print it for ${x.payeeName} to sign.`
            : `${php(x.total)} released.`,
        );
      }}
    >
      <Text size="sm">
        This takes the amount out of Cash on Hand and out of each fund charged. Record it only once
        the payee has the cash and has signed the DV.
      </Text>
      {paysBack && (
        <Text size="sm">
          {x.payeeName} is paid back, so OrgFin also makes a numbered Reimbursement Expense Receipt
          for them to sign.
        </Text>
      )}
      <DateField label="Date released" required value={date} onChange={setDate} />
      {paysBack && fields}
    </FormModal>
  );
}

export function CancelModal({
  expense: x,
  settings,
  go,
  onClose,
}: Props & { settings: Settings; go: Go }) {
  const [date, setDate] = useState(today());
  const [reason, setReason] = useState("");
  const [by, setBy] = useState(treasurer(settings));
  const [redo, setRedo] = useState(x.dvNumber !== null);
  return (
    <FormModal
      title={x.dvNumber ? `Cancel ${x.dvNumber}` : "Cancel this expense"}
      submit={x.dvNumber ? "Cancel the DV" : "Cancel the expense"}
      danger
      onClose={onClose}
      onSubmit={async () => {
        const next = await api.cancelExpense(x.id, date, reason, by, redo);
        done("Cancelled.");
        if (next) go("expenses", next);
      }}
    >
      <Text size="sm">
        {x.releasedOn
          ? "The release is undone: the amount goes back to its funds and to Cash on Hand. Do this only if the cash itself is back."
          : x.withdrawnOn
            ? "The cash already withdrawn stays in Cash on Hand. Deposit it, or use it for the corrected DV."
            : "No cash has moved yet."}
        {x.dvNumber &&
          (x.rerNumber
            ? " The DV and RER numbers stay used and are marked void."
            : " The DV number stays used and is marked void.")}
      </Text>
      <TextField label="Reason" required data-autofocus value={reason} onChange={setReason} />
      <DateField label="Date" required value={date} onChange={setDate} />
      <TextField label="Recorded by" required value={by} onChange={setBy} />
      <Checkbox
        label="Make a copy I can correct"
        checked={redo}
        onChange={(e) => setRedo(e.currentTarget.checked)}
      />
    </FormModal>
  );
}
