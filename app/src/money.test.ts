// SPDX-License-Identifier: GPL-3.0-or-later
import * as fc from "fast-check";
import { describe, expect, it } from "vitest";
import {
  contingency,
  lineAmount,
  parsePesos,
  parseQuantity,
  php,
  plain,
  quantity,
  sum,
} from "./money";

describe("pesos", () => {
  it("reads what a treasurer types", () => {
    for (const [text, centavos] of [
      ["0", 0],
      ["5", 500],
      ["5.", 500],
      [".5", 50],
      ["5.05", 505],
      ["1234.5", 123450],
      ["1,234.50", 123450],
      ["₱12,563.10", 1256310],
      ["PHP 1,000,000", 100000000],
      [" 0.29 ", 29],
    ] as const)
      expect(parsePesos(text), text).toBe(centavos);
  });

  it("refuses anything unclear", () => {
    for (const text of ["", ".", "-5", "1.234", "1,23", "12,34.50", "1.2.3", "1e5", "5 000", "abc"])
      expect(parsePesos(text), text).toBeNull();
    expect(parsePesos("9".repeat(20))).toBeNull();
  });

  it("round-trips every amount", () => {
    fc.assert(
      fc.property(fc.integer({ min: 0, max: 1e14 }), (n) => {
        expect(parsePesos(plain(n))).toBe(n);
        expect(parsePesos(php(n))).toBe(n);
      }),
    );
  });

  it("shows negatives and separators", () => {
    expect(php(-93470)).toBe("-₱934.70");
    expect(php(8557000)).toBe("₱85,570.00");
    expect(plain(7)).toBe("0.07");
  });
});

describe("budget lines", () => {
  it("multiplies without fractions of a centavo", () => {
    expect(lineAmount(10_000, 21_210)).toBe(212_100);
    expect(lineAmount(1_500, 333)).toBe(500);
    expect(lineAmount(333, 100)).toBe(33);
    // Past the point where plain numbers lose digits.
    expect(lineAmount(999_999_999, 100_000_001)).toBe(100_000_000_900_000);
  });

  it("matches the contingency of Resolution 47", () => {
    expect(contingency(1_142_100, 1000)).toBe(114_210);
    expect(contingency(5, 1000)).toBe(1);
    expect(contingency(4, 1000)).toBe(0);
  });

  it("round-trips quantities", () => {
    expect(parseQuantity("1.5")).toBe(1500);
    expect(quantity(1500)).toBe("1.5");
    expect(parseQuantity("1.2345")).toBeNull();
    fc.assert(
      fc.property(fc.integer({ min: 0, max: 1e9 }), (n) => {
        expect(parseQuantity(quantity(n))).toBe(n);
      }),
    );
  });

  it("adds, taking blanks as zero", () => {
    expect(sum([100, null, 50])).toBe(150);
  });
});
