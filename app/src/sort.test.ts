// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { click, sorted } from "./sort";

const columns = {
  no: (r: { no: string; owed: number | null }) => r.no,
  owed: (r: { no: string; owed: number | null }) => r.owed,
};

test("numbers sort as numbers, and blanks stay last", () => {
  const rows = [
    { no: "10", owed: 5 },
    { no: "2", owed: null },
    { no: "2-A", owed: 40 },
  ];
  const by = (order: Parameters<typeof sorted<(typeof rows)[0], keyof typeof columns>>[2]) =>
    sorted(rows, columns, order).map((r) => r.no);
  expect(by(null)).toEqual(["10", "2", "2-A"]);
  expect(by({ by: "no", down: false })).toEqual(["2", "2-A", "10"]);
  expect(by({ by: "owed", down: false })).toEqual(["10", "2-A", "2"]);
  expect(by({ by: "owed", down: true })).toEqual(["2-A", "10", "2"]);
});

test("a second click on the same heading reverses it", () => {
  const first = click(null, "no");
  expect(first).toEqual({ by: "no", down: false });
  expect(click(first, "no")).toEqual({ by: "no", down: true });
  expect(click({ by: "no", down: true }, "owed")).toEqual({ by: "owed", down: false });
});
