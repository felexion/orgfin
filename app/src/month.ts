// SPDX-License-Identifier: GPL-3.0-or-later
// Days of a month, as plain dates with no time zone.

const iso = (d: Date) => d.toISOString().slice(0, 10);
const parts = (month: string) => month.split("-").map(Number) as [number, number];

/** The weeks that a month touches, from Sunday. `month` is `2026-10`. */
export function weeks(month: string): string[][] {
  const [y, m] = parts(month);
  const first = new Date(Date.UTC(y, m - 1, 1));
  const days = first.getUTCDay() + new Date(Date.UTC(y, m, 0)).getUTCDate();
  return Array.from({ length: Math.ceil(days / 7) }, (_, w) =>
    Array.from({ length: 7 }, (_, d) =>
      iso(new Date(Date.UTC(y, m - 1, 1 - first.getUTCDay() + w * 7 + d))),
    ),
  );
}

/** Some months later, or earlier. */
export function shift(month: string, by: number): string {
  const [y, m] = parts(month);
  return iso(new Date(Date.UTC(y, m - 1 + by, 1))).slice(0, 7);
}

/** "October 2026" */
export function monthName(month: string): string {
  return new Date(`${month}-01T00:00:00`).toLocaleDateString("en-PH", {
    month: "long",
    year: "numeric",
  });
}

/** The day some days later. */
export function plusDays(day: string, by: number): string {
  const d = new Date(`${day}T00:00:00Z`);
  d.setUTCDate(d.getUTCDate() + by);
  return iso(d);
}
