// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment node
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, test } from "vitest";
import { manifest } from "./manifest.mjs";

/** A key and signatures in the shape `tauri signer` makes. */
function signer() {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const id = Buffer.from("12345678");
  const raw = publicKey.export({ format: "der", type: "spki" }).subarray(-32);
  const wrap = (...lines) => Buffer.from(lines.join("\n")).toString("base64");
  return {
    publicKey: wrap("comment", Buffer.concat([Buffer.from("Ed"), id, raw]).toString("base64")),
    sign(file, version) {
      const hash = createHash("blake2b512").update(file).digest();
      const sig = sign(null, hash, privateKey);
      const comment = `timestamp:1\tfile:x\tversion:${version}`;
      const whole = sign(null, Buffer.concat([sig, Buffer.from(comment)]), privateKey);
      const line = Buffer.concat([Buffer.from("ED"), id, sig]).toString("base64");
      return wrap("comment", line, `trusted comment: ${comment}`, whole.toString("base64"));
    },
  };
}

const V = "0.3.0-alpha.8";
const SETUP = `OrgFin_${V}_x64-setup.exe`;
let folder = "";
const key = signer();
const put = (name, version = V, by = key) => {
  writeFileSync(join(folder, name), name);
  writeFileSync(join(folder, `${name}.sig`), by.sign(name, version));
};
const make = () => manifest(folder, V, key.publicKey, new Date(0));
beforeEach(() => {
  folder = mkdtempSync(join(tmpdir(), "orgfin-manifest-"));
});
afterEach(() => rmSync(folder, { recursive: true }));

test("each computer gets its own file", () => {
  put(SETUP);
  put(`OrgFin_${V}_universal.app.tar.gz`);
  put(`OrgFin_${V}_amd64.AppImage`);
  writeFileSync(join(folder, `OrgFin_${V}_amd64.deb`), "by hand");
  const { platforms } = make();
  expect(Object.keys(platforms).sort()).toEqual([
    "darwin-aarch64",
    "darwin-x86_64",
    "linux-x86_64-appimage",
    "windows-x86_64",
  ]);
  expect(platforms["windows-x86_64"].url).toBe(
    `https://github.com/felexion/orgfin/releases/download/v${V}/${SETUP}`,
  );
});

test("a bad signature stops the release", () => {
  put(SETUP, "0.3.0-alpha.6");
  expect(make).toThrow("not signed for version");
  put(SETUP, V, signer());
  expect(make).toThrow("does not match");
  put(SETUP);
  writeFileSync(join(folder, SETUP), "changed");
  expect(make).toThrow("does not match");
});

test("the Windows installer is never left out", () => {
  put(`OrgFin_${V}_amd64.AppImage`);
  expect(make).toThrow("no Windows installer");
});
