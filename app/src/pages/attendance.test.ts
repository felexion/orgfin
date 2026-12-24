// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import type { FinesRow } from "../api";
import { cell, matching, next, windowOf } from "./attendance";

test("cells read like the paper sheet", () => {
  expect([cell(null, 5000), cell(false, 5000), cell(true, 5000), cell(true, 7550)]).toEqual([
    "",
    "0",
    "50",
    "75.50",
  ]);
  expect([next(null), next(false), next(true)]).toEqual([false, true, null]);
});

test("the newest events show first, and every event can be reached", () => {
  expect(windowOf(3, 4, 0)).toEqual({ from: 0, to: 3 });
  expect(windowOf(6, 4, 0)).toEqual({ from: 2, to: 6 });
  expect(windowOf(6, 4, 4)).toEqual({ from: 0, to: 4 });
  expect(windowOf(0, 4, 0)).toEqual({ from: 0, to: 0 });
});

test("students are found by words in any order", () => {
  const row = (name: string, studentId: string, yearLevel: string, course: string | null) =>
    ({ name, studentId, yearLevel, course }) as FinesRow;
  const rows = [
    row("Reyes, Ana", "26-0001", "1", null),
    row("Abad, Ben", "26-0002", "2", "BS Physics"),
  ];
  expect(matching(rows, "physics")).toEqual([rows[1]]);
  expect(matching(rows, "ana reyes")).toEqual([rows[0]]);
  expect(matching(rows, "2nd 26-")).toEqual([rows[1]]);
  expect(matching(rows, " ")).toEqual(rows);
});
