// SPDX-License-Identifier: GPL-3.0-or-later
// Small rules of the promissory notes.

import type { Note, NotesBook } from "../api";

/** The same day some months later, or the last day of a shorter month. */
export function monthsAfter(iso: string, months: number): string {
  const [year = 0, month = 1, day = 1] = iso.split("-").map(Number);
  if (!iso || Number.isNaN(year + month + day)) return "";
  const to = new Date(Date.UTC(year, month - 1 + months, 1));
  const last = new Date(Date.UTC(year, month + months, 0)).getUTCDate();
  to.setUTCDate(Math.min(day, last));
  return to.toISOString().slice(0, 10);
}

/** Unpaid after the promised date. */
export const overdue = (n: Note, day: string) => n.status === "open" && n.dueOn < day;

/** What a note is called: its number, or the one from the old books. */
export const noteName = (n: Note) =>
  n.number ?? (n.reference ? `Old note ${n.reference}` : "Old note");

/** How many more fee notes may be written. Null before the limit is known. */
export const notesLeft = (p: NotesBook["policy"]) =>
  p.cap === null ? null : Math.max(0, p.cap - p.used);
