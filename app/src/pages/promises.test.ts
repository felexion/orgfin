// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { monthsAfter } from "./promises";

test("a promised date is a month later, within the month", () => {
  expect(monthsAfter("2026-08-12", 1)).toBe("2026-09-12");
  expect(monthsAfter("2026-08-31", 1)).toBe("2026-09-30");
  expect(monthsAfter("2027-01-31", 1)).toBe("2027-02-28");
  expect(monthsAfter("2026-12-05", 2)).toBe("2027-02-05");
  expect(monthsAfter("", 1)).toBe("");
});
