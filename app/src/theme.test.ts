// SPDX-License-Identifier: GPL-3.0-or-later
import * as fc from "fast-check";
import { expect, test } from "vitest";
import { ACCENTS, BACKGROUND, contrast, shades } from "./theme";

test("any accent stays readable on both themes", () => {
  const byte = fc.integer({ min: 0, max: 255 });
  fc.assert(
    fc.property(fc.tuple(byte, byte, byte), fc.boolean(), (rgb, dark) => {
      const hex = `#${rgb.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
      const s = shades(hex, dark);
      expect(s.accent).toMatch(/^#[0-9a-f]{6}$/);
      expect(contrast(s.accent, s.ink)).toBeGreaterThanOrEqual(4.5);
      expect(contrast(s.accent, BACKGROUND[dark ? "dark" : "light"])).toBeGreaterThanOrEqual(4.5);
    }),
  );
});

test("the offered colors keep their dark partner", () => {
  for (const [light, dark] of ACCENTS) expect(shades(light, true).accent).toBe(dark);
});
