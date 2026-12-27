// SPDX-License-Identifier: GPL-3.0-or-later
// Writes src-tauri/licenses/third-party.txt: the license and notice files of
// every Rust crate and npm package that ends up in the app. Runs
// before each `pnpm tauri build`, so the list always matches the lockfiles.

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const app = join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(app, "src-tauri/licenses/third-party.txt");
const LICENSE_FILE = /^(licen[sc]e|copying|copyright|notice|unlicense|ofl)/i;

function texts(dir) {
  return readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && LICENSE_FILE.test(f.name))
    .map((f) => readFileSync(join(dir, f.name), "utf8").replace(/\r\n/g, "\n").trim())
    .filter(Boolean);
}

const TARGETS = {
  win32: "x86_64-pc-windows-msvc",
  darwin: "aarch64-apple-darwin",
  linux: "x86_64-unknown-linux-gnu",
};

/** Crates linked into the app on this system: normal dependencies, no build or test tools. */
function crates() {
  const meta = JSON.parse(
    execFileSync(
      "cargo",
      ["metadata", "--format-version=1", "--locked", `--filter-platform=${TARGETS[process.platform]}`],
      { cwd: app, maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "inherit"] },
    ).toString(),
  );
  const packages = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const root = meta.packages.find((p) => p.name === "orgfin-desktop");
  const seen = new Set([root.id]);
  for (const id of seen)
    for (const dep of nodes.get(id).deps)
      if (dep.dep_kinds.some((k) => k.kind === null)) seen.add(dep.pkg);
  return [...seen]
    .map((id) => packages.get(id))
    .filter((p) => p.source) // OrgFin's own crates have none.
    .map((p) => ({
      name: `${p.name} ${p.version}`,
      license: p.license ?? "see below",
      by: p.authors.join(", "),
      url: p.repository ?? `https://crates.io/crates/${p.name}`,
      texts: texts(dirname(p.manifest_path)),
    }));
}

/** npm packages bundled into the screens, followed from package.json. */
function npmPackages() {
  const found = new Map();
  const visit = (dir) => {
    const own = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    for (const name of Object.keys(own.dependencies ?? {})) {
      const at = locate(dir, name);
      const p = JSON.parse(readFileSync(join(at, "package.json"), "utf8"));
      const key = `${p.name} ${p.version}`;
      if (found.has(key)) continue;
      const by = typeof p.author === "string" ? p.author : (p.author?.name ?? "");
      const repo = typeof p.repository === "string" ? p.repository : p.repository?.url;
      found.set(key, {
        name: key,
        license: p.license ?? "see below",
        by,
        url: repo ?? `https://www.npmjs.com/package/${p.name}`,
        texts: texts(at),
      });
      visit(at);
    }
  };
  visit(app);
  return [...found.values()];
}

/** Node's lookup: node_modules beside the package, then in each folder above. */
function locate(from, name) {
  for (let dir = realpathSync(from); ; dir = dirname(dir)) {
    const at = join(dir, "node_modules", name);
    try {
      readFileSync(join(at, "package.json"));
      return at;
    } catch {
      if (dir === dirname(dir)) throw new Error(`${name} is not installed. Run pnpm install.`);
    }
  }
}

const all = [...crates(), ...npmPackages()].sort((a, b) => a.name.localeCompare(b.name, "en"));

// Many packages share one text word for word, so each text is printed once.
const groups = new Map();
for (const p of all)
  for (const text of p.texts) groups.set(text, [...(groups.get(text) ?? []), p.name]);

const line = "-".repeat(78);
const parts = [
  "OrgFin is made with the open-source packages below. Each keeps its own license.",
  "The list comes first, then the license and notice texts the packages ship with.",
  "A package that ships no file is under the standard text of the license it names,",
  "printed below with the packages that do ship it.",
  line,
  ...all.map((p) => {
    const none = p.texts.length ? "" : `\n  (ships no license file${p.by ? `; by ${p.by}` : ""})`;
    return `${p.name}: ${p.license}\n  ${p.url}${none}`;
  }),
];
for (const [text, names] of groups) parts.push(line, `${names.join(", ")}:`, "", text);
writeFileSync(out, `${parts.join("\n")}\n`);
console.log(`${all.length} packages, ${groups.size} license texts: ${out}`);
