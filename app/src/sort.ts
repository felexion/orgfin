// SPDX-License-Identifier: GPL-3.0-or-later
// The order of a list, chosen by clicking a column heading.

export type Value = string | number | null | undefined;

export interface Order<K extends string = string> {
  by: K;
  down: boolean;
}

const words = new Intl.Collator("en", { numeric: true, sensitivity: "base" });

/** Numbers as numbers, also inside text: 2 comes before 10. */
export function compare(a: Value, b: Value): number {
  if (typeof a === "number" && typeof b === "number") return a - b;
  return words.compare(String(a ?? ""), String(b ?? ""));
}

/** Rows in the order asked for. Blanks come last both ways, and ties stay as they were. */
export function sorted<T, K extends string>(
  rows: T[],
  columns: Record<K, (row: T) => Value>,
  order: Order<K> | null,
): T[] {
  const value = order && columns[order.by];
  if (!value) return rows;
  const blank = (v: Value) => v === null || v === undefined || v === "";
  return [...rows].sort((x, y) => {
    const [a, b] = [value(x), value(y)];
    if (blank(a) || blank(b)) return Number(blank(a)) - Number(blank(b));
    return order.down ? compare(b, a) : compare(a, b);
  });
}

/** A first click sorts upward, and the next ones reverse it. */
export const click = <K extends string>(order: Order<K> | null, by: K): Order<K> => ({
  by,
  down: order?.by === by && !order.down,
});

const place = (list: string) => `orgfin.order.${list}`;

export function remembered(list: string): Order | null {
  try {
    const saved = JSON.parse(localStorage.getItem(place(list)) ?? "null");
    return typeof saved?.by === "string" ? { by: saved.by, down: saved.down === true } : null;
  } catch {
    return null;
  }
}

export function remember(list: string, order: Order) {
  localStorage.setItem(place(list), JSON.stringify(order));
}
