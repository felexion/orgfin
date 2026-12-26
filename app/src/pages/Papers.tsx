// SPDX-License-Identifier: GPL-3.0-or-later
// Dialogs that make a numbered paper, and what they show once it is made.

import { Alert, SegmentedControl, Text } from "@mantine/core";
import { save } from "@tauri-apps/plugin-dialog";
import { type ReactNode, useState } from "react";
import { api, type InCharge, type Issued, type Settings } from "../api";
import { DateField, done, FormModal, later, today, useSettings } from "../ui";
import { DocumentButtons } from "./Documents";
import { useSigners } from "./ExpenseSteps";

/** The paper is made: print it or save it. */
export function MadeModal({
  title,
  paper,
  what,
  children,
  onClose,
}: {
  title: string;
  paper: Issued;
  /** How a sentence names it, such as "note". */
  what: string;
  children?: ReactNode;
  onClose: () => void;
}) {
  return (
    <FormModal title={title} onClose={onClose} onSubmit={async () => undefined}>
      <Text size="sm">
        <b className="num">{paper.number}</b> is ready.
      </Text>
      {children}
      <DocumentButtons id={paper.documentId} number={paper.number} what={what} />
    </FormModal>
  );
}

interface PaperProps {
  title: string;
  submit: string;
  what: string;
  /** Who signs it. */
  roles: (keyof InCharge)[];
  /** The paper can't be dated before this day. */
  from?: string;
  issue: (date: string, people: InCharge) => Promise<Issued>;
  children: ReactNode;
  onClose: () => void;
}

/** Asks for the date and the signers, then makes the paper. */
export function PaperModal(props: PaperProps) {
  const settings = useSettings().data;
  const [paper, setPaper] = useState<Issued | null>(null);
  if (paper)
    return (
      <MadeModal title={props.title} paper={paper} what={props.what} onClose={props.onClose} />
    );
  return settings ? <PaperForm {...props} settings={settings} onMade={setPaper} /> : null;
}

function PaperForm({
  title,
  submit,
  roles,
  from,
  issue,
  children,
  settings,
  onMade,
  onClose,
}: PaperProps & { settings: Settings; onMade: (paper: Issued) => void }) {
  const [date, setDate] = useState(later(from ?? "", today()));
  const { fields, people } = useSigners(settings, roles);
  return (
    <FormModal
      prints
      title={title}
      submit={submit}
      size="lg"
      onClose={onClose}
      onSubmit={async () => {
        onMade(await issue(date, people));
        return false;
      }}
    >
      {children}
      <DateField label="Date" required value={date} onChange={setDate} />
      {fields}
    </FormModal>
  );
}

/** Saves the list of what members still owe. */
export function BalancesModal({ scope, onClose }: { scope: "all" | "notes"; onClose: () => void }) {
  const [format, setFormat] = useState<"xlsx" | "pdf">("pdf");
  const title = scope === "all" ? "Outstanding balances" : "Unpaid promissory notes";
  return (
    <FormModal
      title={title}
      submit="Choose where to save"
      onClose={onClose}
      onSubmit={async () => {
        const path = await save({
          title: "Save the list",
          defaultPath: `${title} ${today()}.${format}`,
          filters: [
            format === "xlsx"
              ? { name: "Excel workbook", extensions: ["xlsx"] }
              : { name: "PDF", extensions: ["pdf"] },
          ],
        });
        if (!path) return false;
        done(`List ${await api.exportBalances(scope, format, path, today())} saved.`);
      }}
    >
      <Text size="sm">
        {scope === "all"
          ? "Every member with an unpaid fee, fine or promissory note, with each amount. For the President."
          : "Every unpaid promissory note with its promised date, overdue ones first. For following up."}
      </Text>
      <SegmentedControl
        aria-label="File type"
        data={[
          { value: "pdf", label: "PDF to sign" },
          { value: "xlsx", label: "Excel" },
        ]}
        value={format}
        onChange={(v) => setFormat(v as "xlsx" | "pdf")}
      />
      <Alert color="yellow">
        <Text size="sm">
          The file has names beside debts. Give it only to the officers who collect them, and delete
          copies you no longer need.
        </Text>
      </Alert>
    </FormModal>
  );
}
