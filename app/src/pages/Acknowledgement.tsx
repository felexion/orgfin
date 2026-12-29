// SPDX-License-Identifier: GPL-3.0-or-later
// The Acknowledgement Receipt: what a vendor who can't issue an official
// receipt signs instead.

import { Button, Group, Text } from "@mantine/core";
import { useState } from "react";
import { api, type Issued, type PaidLine } from "../api";
import { php } from "../money";
import { DateField, done, FormModal, later, TextField, today, useClosed } from "../ui";
import { DocumentButtons } from "./Documents";
import { MadeModal } from "./Papers";

/** The number of a receipt: the official one, or its Acknowledgement Receipt. */
export function ReceiptNo({
  line: r,
  date,
  fixed,
}: {
  line: PaidLine;
  /** When it was bought. */
  date: string;
  /** Too late to make or void one. */
  fixed: boolean;
}) {
  const closed = useClosed();
  const [dialog, setDialog] = useState<"make" | "void" | Issued | null>(null);
  const close = () => setDialog(null);
  return (
    <>
      {r.arDocumentId && r.arNumber ? (
        <>
          {r.arNumber}
          <Text size="xs" c="dimmed">
            For {r.vendor}
          </Text>
          <Group gap={0}>
            <DocumentButtons small id={r.arDocumentId} number={r.arNumber} what="AR" />
            {!fixed && !closed && (
              <Button
                size="compact-xs"
                variant="subtle"
                color="red"
                aria-label={`Void ${r.arNumber}`}
                onClick={() => setDialog("void")}
              >
                Void
              </Button>
            )}
          </Group>
        </>
      ) : (
        r.reference ||
        (!fixed && !closed && (
          <Button
            size="compact-xs"
            variant="subtle"
            aria-label={`Make an Acknowledgement Receipt for ${r.particulars}`}
            onClick={() => setDialog("make")}
          >
            None? Make an AR
          </Button>
        ))
      )}
      {dialog === "make" && <MakeModal line={r} date={date} onClose={close} onMade={setDialog} />}
      {dialog === "void" && <VoidModal line={r} onClose={close} />}
      {dialog && typeof dialog === "object" && (
        <MadeModal title="Acknowledgement Receipt" paper={dialog} what="AR" onClose={close}>
          <Text size="sm">Print it and have {r.vendor ?? "the vendor"} sign it.</Text>
        </MadeModal>
      )}
    </>
  );
}

function MakeModal({
  line: r,
  date: bought,
  onClose,
  onMade,
}: {
  line: PaidLine;
  date: string;
  onClose: () => void;
  onMade: (paper: Issued) => void;
}) {
  const [vendor, setVendor] = useState("");
  const [date, setDate] = useState(later(today(), bought));
  return (
    <FormModal
      title="Make an Acknowledgement Receipt"
      submit="Make it"
      onClose={onClose}
      onSubmit={async () => {
        onMade(await api.issueAr(r.id, vendor, date));
        return false;
      }}
    >
      <Text size="sm">
        For {r.particulars}, {php(r.amount)}, when the seller can't issue an official receipt. The
        seller signs it to say the money was received.
      </Text>
      <TextField
        label="Name of the vendor"
        required
        data-autofocus
        value={vendor}
        onChange={setVendor}
      />
      <DateField label="Date" required value={date} onChange={setDate} />
    </FormModal>
  );
}

function VoidModal({ line: r, onClose }: { line: PaidLine; onClose: () => void }) {
  const [date, setDate] = useState(today());
  const [reason, setReason] = useState("");
  return (
    <FormModal
      title={`Void ${r.arNumber}`}
      submit="Void it"
      danger
      onClose={onClose}
      onSubmit={async () => {
        await api.voidAr(r.id, date, reason);
        done("The Acknowledgement Receipt is void.");
      }}
    >
      <Text size="sm">
        Its number stays used. You can then correct the receipt or make a new one.
      </Text>
      <TextField label="Reason" required data-autofocus value={reason} onChange={setReason} />
      <DateField label="Date" required value={date} onChange={setDate} />
    </FormModal>
  );
}
