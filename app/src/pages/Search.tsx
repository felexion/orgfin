// SPDX-License-Identifier: GPL-3.0-or-later
// Ctrl+K: jump to a page or a record.

import { Modal, Text, TextInput } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { type Go, useNav } from "../App";
import { api } from "../api";
import { showDate } from "../ui";
import { useMembers, useSessions } from "./Enrollment";
import { useFines } from "./Fines";
import { useLiquidations } from "./Liquidation";
import { LEGAL, MANUAL } from "./manual";
import { useNotes } from "./NotesForms";
import { usePettyCash } from "./PettyCash";
import { noteName } from "./promises";
import { useResolutions } from "./Resolutions";

interface Hit {
  key: string;
  label: string;
  kind: string;
  open: () => void;
}

const SHOWN = 12;

export function Search({ go, onClose }: { go: Go; onClose: () => void }) {
  const nav = useNav();
  const expenses = useQuery({ queryKey: ["expenses"], queryFn: api.expenses });
  const resolutions = useResolutions();
  const members = useMembers();
  const sessions = useSessions();
  const liquidations = useLiquidations();
  const receipts = useQuery({ queryKey: ["receipts"], queryFn: api.receipts });
  const petty = usePettyCash();
  const notes = useNotes();
  const fines = useFines();
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);

  const all: Hit[] = [
    ...nav
      .flatMap((n) => n.items)
      .map(([page, label]) => ({
        key: page,
        label,
        kind: "Page",
        open: () => go(page),
      })),
    ...(expenses.data ?? []).map((x) => ({
      key: `x${x.id}`,
      label: [x.dvNumber, x.project, x.payee].filter(Boolean).join(", "),
      kind: "Expense",
      open: () => go("expenses", x.id),
    })),
    ...(resolutions.data ?? []).map((r) => ({
      key: `r${r.id}`,
      label: `No. ${r.number}: ${r.title}`,
      kind: "Resolution",
      open: () => go("resolutions", r.id),
    })),
    ...(fines.data?.events ?? []).map((e) => ({
      key: `e${e.id}`,
      label: `${e.name}, ${showDate(e.date)}`,
      kind: "Event",
      open: () => go("fines", e.id),
    })),
    ...(sessions.data ?? []).map((s) => ({
      key: `s${s.id}`,
      label: `${s.label}, ${showDate(s.date)}`,
      kind: "Session",
      open: () => go("enrollment", s.id),
    })),
    ...(members.data ?? []).map((m) => ({
      key: `m${m.id}`,
      label: [m.name, m.studentId].filter(Boolean).join(", "),
      kind: "Member",
      open: () => go("members", undefined, m.studentId ?? m.name),
    })),
    ...(liquidations.data ?? []).map((l) => ({
      key: `l${l.expenseId}`,
      label: [l.lrNumber, l.project, l.payee].filter(Boolean).join(", "),
      kind: "Liquidation",
      open: () => go("liquidation", l.expenseId),
    })),
    ...(petty.data?.vouchers ?? []).map((v) => ({
      key: `v${v.id}`,
      label: [v.number, v.purpose, v.payee].join(", "),
      kind: "Petty cash voucher",
      open: () => go("petty", v.id),
    })),
    ...(notes.data?.notes ?? []).map((n) => ({
      key: `n${n.id}`,
      label: [noteName(n), n.name].join(", "),
      kind: "Promissory note",
      open: () => go("notes", n.id),
    })),
    ...(receipts.data ?? []).map((r) => ({
      key: `c${r.id}`,
      label: `${r.receiptNo}, ${r.payer || "spoiled page"}, ${showDate(r.date)}`,
      kind: "Receipt",
      open: () =>
        r.pays === "fines"
          ? go("fines", undefined, r.receiptNo)
          : r.pays === "note"
            ? go("notes", undefined, r.receiptNo)
            : r.pays === "income"
              ? go("journal", undefined, r.receiptNo)
              : r.pays === null && r.sessionId === null
                ? go("booklets")
                : go("enrollment", r.sessionId ?? undefined, r.receiptNo),
    })),
    ...[...MANUAL, ...LEGAL].map((m) => ({
      key: `h${m.slug}`,
      label: m.title,
      kind: m.slug.startsWith("legal/") ? "Legal" : "User Manual",
      open: () => go("help", undefined, m.slug),
    })),
  ];
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const hits = all
    .filter((h) => words.every((w) => `${h.label} ${h.kind}`.toLowerCase().includes(w)))
    .slice(0, SHOWN);
  const choose = (h: Hit | undefined) => {
    if (!h) return;
    onClose();
    h.open();
  };
  return (
    <Modal opened onClose={onClose} withCloseButton={false} size="lg" yOffset="12vh">
      <TextInput
        data-autofocus
        aria-label="Search"
        placeholder="Page, member, student ID, receipt, document number, event"
        value={text}
        onChange={(e) => {
          setText(e.currentTarget.value);
          setAt(0);
        }}
        onKeyDown={(e) => {
          const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
          if (step && hits.length) {
            e.preventDefault();
            setAt((at + step + hits.length) % hits.length);
          } else if (e.key === "Enter") {
            e.preventDefault();
            choose(hits[at]);
          }
        }}
      />
      <div className="hits" role="listbox" aria-label="Results">
        {hits.map((h, i) => (
          <button
            key={h.key}
            type="button"
            role="option"
            className="hit"
            aria-selected={i === at}
            onMouseMove={() => setAt(i)}
            onClick={() => choose(h)}
          >
            {h.label}
            <small>{h.kind}</small>
          </button>
        ))}
        {hits.length === 0 && (
          <Text size="sm" c="dimmed" ta="center" p="md">
            Nothing matches.
          </Text>
        )}
      </div>
    </Modal>
  );
}
