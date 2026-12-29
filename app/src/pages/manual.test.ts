// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { type Block, LEGAL, MANUAL, parse, target } from "./manual";

const names = (files: object) => Object.keys(files).map((f) => f.replace(/^.*\/|\.\w+$/g, ""));

const flat = (blocks: Block[]): Block[] =>
  blocks.flatMap((b) => (b.is === "note" ? [b, ...flat(b.blocks)] : [b]));

test("every page of the manual is in the app", () => {
  const files = names(import.meta.glob("../../../docs/manual/*.md", { query: "?raw" }));
  expect(MANUAL.map((m) => m.slug).sort()).toEqual(files.sort());
});

test("every legal page is in the app, with a version and a date", () => {
  const files = names(import.meta.glob("../../../docs/legal/*.md", { query: "?raw" }));
  expect(LEGAL.map((m) => m.slug).sort()).toEqual(files.map((f) => `legal/${f}`).sort());
  for (const page of LEGAL)
    expect(page.blocks[0], page.slug).toEqual({
      is: "text",
      text: expect.stringMatching(/^Version \d+, \w+ \d+, \d{4}$/),
    });
});

test("every link and picture in the manual leads somewhere", () => {
  const screens = names(import.meta.glob("../../../docs/public/screens/*.png", { query: "?url" }));
  for (const page of [...MANUAL, ...LEGAL]) {
    for (const b of flat(page.blocks))
      if (b.is === "picture") expect(screens).toContain(b.src.replace(/^\/screens\/|\.png$/g, ""));
    for (const [, href = ""] of JSON.stringify(page.blocks).matchAll(/\]\((.+?)\)/g)) {
      const to = target(href);
      if ("url" in to) {
        expect(to.url).toMatch(
          /^https:\/\/((felexion\.github\.io|github\.com\/felexion)\/orgfin|privacy\.gov\.ph)\//,
        );
        continue;
      }
      const found = [...MANUAL, ...LEGAL].find((m) => m.slug === to.slug);
      expect(found, `${page.slug}: ${href}`).toBeDefined();
      const ids = found?.blocks.map((x) => (x.is === "heading" ? x.id : ""));
      if (to.id) expect(ids, `${page.slug}: ${href}`).toContain(to.id);
    }
  }
});

test("markdown is read as written", () => {
  expect(
    parse(
      "---\ntitle: T\n---\n# A\n\n1. One\n2. Two\n\n| H |\n| --- |\n| x |\n\n::: warning Mind\nText\n:::",
    ),
  ).toEqual([
    { is: "heading", level: 1, text: "A", id: "a" },
    { is: "list", ordered: true, items: ["One", "Two"] },
    { is: "table", rows: [["H"], ["x"]] },
    { is: "note", kind: "warning", title: "Mind", blocks: [{ is: "text", text: "Text" }] },
  ]);
});
