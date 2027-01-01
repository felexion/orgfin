// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment node
import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

test("the window's security policy closes what default-src leaves open", () => {
  const conf = new URL("../src-tauri/tauri.conf.json", import.meta.url);
  const rules = JSON.parse(readFileSync(conf, "utf8")).app.security.csp.split("; ");
  expect(rules).toContain("default-src 'self'");
  for (const name of ["base-uri", "form-action", "object-src"])
    expect(rules).toContain(`${name} 'none'`);
});
