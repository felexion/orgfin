// SPDX-License-Identifier: GPL-3.0-or-later
// Small rules of the fines sheet.

import type { FinesRow, Missed } from "../api";
import { plain } from "../money";

const YEAR: Record<string, string> = {
  "1": "1st year",
  "2": "2nd year",
  "3": "3rd year",
  "4": "4th year",
  irregular: "irregular",
};

/** A cell as the paper sheet has it: blank, 0, or the fine. */
export const cell = (missed: Missed, rate: number): string =>
  missed === null ? "" : missed ? plain(rate).replace(/\.00$/, "") : "0";

/** What the headings of a list of members sort by. */
export const MEMBER_ORDER = {
  name: (r: Listed) => r.name,
  id: (r: Listed) => r.studentId,
  course: (r: Listed) => r.course,
  year: (r: Listed) => r.yearLevel,
};

/** What a click on a cell does: blank, present, missed, and blank again. */
export const next = (missed: Missed): Missed => (missed === null ? false : missed ? null : true);

/** Which events to show, `back` events before the newest. */
export function windowOf(events: number, fit: number, back: number): { from: number; to: number } {
  const to = Math.max(Math.min(events, fit), events - back);
  return { from: Math.max(0, to - fit), to };
}

type Listed = Pick<FinesRow, "name" | "studentId" | "yearLevel" | "course">;

/** Rows that have every word typed, in the name, student ID, course, year, or `also`. */
export function matching<T extends Listed>(
  rows: T[],
  filter: string,
  also: (row: T) => string = () => "",
): T[] {
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return rows;
  return rows.filter((r) => {
    const text = [r.name, r.studentId, YEAR[r.yearLevel ?? ""], r.course, also(r)]
      .join(" ")
      .toLowerCase();
    return words.every((w) => text.includes(w));
  });
}
