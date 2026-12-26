// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { plusDays, shift, weeks } from "./month";

test("a month is laid out in whole weeks from Sunday", () => {
  const october = weeks("2026-10");
  expect(october).toHaveLength(5);
  expect(october[0]?.[0]).toBe("2026-09-27");
  expect(october[0]?.[4]).toBe("2026-10-01");
  expect(october[4]?.[6]).toBe("2026-10-31");
  // Four weeks exactly, and six.
  expect(weeks("2026-02")).toHaveLength(4);
  expect(weeks("2026-08")).toHaveLength(6);
});

test("months and days pass the end of the year", () => {
  expect(shift("2026-12", 1)).toBe("2027-01");
  expect(shift("2026-01", -1)).toBe("2025-12");
  expect(plusDays("2026-12-28", 6)).toBe("2027-01-03");
});
