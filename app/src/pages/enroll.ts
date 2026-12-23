// SPDX-License-Identifier: GPL-3.0-or-later
// Small rules of the payment desk and the cash count.

/** Centavos. The twenty is both a bill and a coin. */
export const CASH = [100000, 50000, 20000, 10000, 5000, 2000, 1000, 500, 100, 25] as const;

/** Pieces of each bill and coin to centavos. Null when nothing is counted yet. */
export function counted(pieces: Record<number, string>): number | null {
  const typed = CASH.filter((c) => (pieces[c] ?? "").trim() !== "");
  if (typed.length === 0) return null;
  return typed.reduce((n, c) => n + c * Number(pieces[c]), 0);
}

/** What was typed in the search, placed in the fields of a new member. */
export function fromSearch(text: string): {
  studentId: string;
  lastName: string;
  firstName: string;
} {
  const t = text.trim().replace(/\s+/g, " ");
  if (/\d/.test(t)) return { studentId: t, lastName: "", firstName: "" };
  const [last = "", ...rest] = t.split(",");
  if (rest.length)
    return { studentId: "", lastName: last.trim(), firstName: rest.join(",").trim() };
  // "Ana Maria Cruz": the last word is the family name.
  const words = t.split(" ");
  const family = words.length > 1 ? (words.pop() ?? "") : "";
  return family
    ? { studentId: "", lastName: family, firstName: words.join(" ") }
    : { studentId: "", lastName: t, firstName: "" };
}
