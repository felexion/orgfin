// SPDX-License-Identifier: GPL-3.0-or-later
// Writes latest.json, the list of signed files that OrgFin's updater reads
// from a release: node scripts/manifest.mjs <folder> <version>
// Every signature is checked first, with the public key the app was built
// with, so a wrong key stops the release and not the people updating.

import { createHash, createPublicKey, verify } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const DOWNLOADS = "https://github.com/felexion/orgfin/releases/download";

/** Which computers take which file. A .deb and a .dmg are installed by hand. */
const PLATFORMS = [
  [/-setup\.exe$/, ["windows-x86_64"]],
  [/\.app\.tar\.gz$/, ["darwin-aarch64", "darwin-x86_64"]],
  [/\.AppImage$/, ["linux-x86_64-appimage"]],
];

const text = (base64) => Buffer.from(base64.trim(), "base64").toString("utf8").split(/\r?\n/);

/** Ed25519, with the 12 bytes that say so in front of the raw key. */
const verified = (key, data, signature) =>
  verify(
    null,
    data,
    createPublicKey({
      key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), key]),
      format: "der",
      type: "spki",
    }),
    signature,
  );

/** Checks a minisign signature as `tauri signer` writes it. */
export function check(file, signature, publicKey, version) {
  const key = Buffer.from(text(publicKey)[1], "base64");
  const [, line, trusted, whole] = text(signature);
  const sig = Buffer.from(line, "base64");
  if (!key.subarray(2, 10).equals(sig.subarray(2, 10)))
    throw new Error("It was signed with another key than the one in tauri.conf.json.");
  const comment = trusted.replace(/^trusted comment: /, "");
  const hash = createHash("blake2b512").update(file).digest();
  if (
    sig.subarray(0, 2).toString() !== "ED" ||
    !verified(key.subarray(10), hash, sig.subarray(10)) ||
    !verified(
      key.subarray(10),
      Buffer.concat([sig.subarray(10), Buffer.from(comment)]),
      Buffer.from(whole, "base64"),
    )
  )
    throw new Error("The signature does not match the file.");
  if (!comment.split("\t").includes(`version:${version}`))
    throw new Error(`It was not signed for version ${version}: ${comment}`);
}

export function manifest(folder, version, publicKey, today) {
  const platforms = {};
  for (const name of readdirSync(folder)) {
    const found = PLATFORMS.find(([pattern]) => pattern.test(name));
    if (!found) continue;
    const signature = readFileSync(join(folder, `${name}.sig`), "utf8").trim();
    try {
      check(readFileSync(join(folder, name)), signature, publicKey, version);
    } catch (e) {
      throw new Error(`${name}: ${e.message}`);
    }
    for (const platform of found[1]) {
      if (platforms[platform]) throw new Error(`Two files are for ${platform}.`);
      platforms[platform] = { url: `${DOWNLOADS}/v${version}/${name}`, signature };
    }
  }
  if (!platforms["windows-x86_64"]) throw new Error("There is no Windows installer.");
  return { version, pub_date: today.toISOString(), platforms };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [folder, version] = process.argv.slice(2);
  const conf = JSON.parse(
    readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"),
  );
  const made = manifest(folder, version, conf.plugins.updater.pubkey, new Date());
  writeFileSync(join(folder, "latest.json"), `${JSON.stringify(made, null, 2)}\n`);
  console.log(`latest.json: ${Object.keys(made.platforms).join(", ")}`);
}
