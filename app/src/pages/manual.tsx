// SPDX-License-Identifier: GPL-3.0-or-later
// The User Manual, from the same files as the website. This reads only the
// Markdown those files use, and never turns their text into HTML.

import { Alert, Table } from "@mantine/core";
import type { ReactNode } from "react";

const TEXTS = import.meta.glob<string>(["../../../docs/manual/*.md", "../../../docs/legal/*.md"], {
  query: "?raw",
  import: "default",
  eager: true,
});
const PICTURES = import.meta.glob<string>("../../../docs/public/screens/*.png", {
  query: "?url",
  import: "default",
  eager: true,
});

/** In the order of the website's sidebar, docs/.vitepress/config.ts. */
const ORDER = [
  "index",
  "setup",
  "enrollment",
  "members",
  "fines",
  "notes",
  "clearance",
  "income",
  "projects",
  "budgets",
  "audit",
  "expenses",
  "reimburse",
  "liquidation",
  "petty",
  "counts",
  "booklets",
  "statements",
  "meeting",
  "calendar",
  "semesters",
  "turnover",
  "backup",
  "move",
  "settings",
  "problems",
  "messages",
  "assistant",
];

export type Block =
  | { is: "heading"; level: number; text: string; id: string }
  | { is: "text"; text: string }
  | { is: "list"; ordered: boolean; items: string[] }
  | { is: "table"; rows: string[][] }
  | { is: "picture"; alt: string; src: string }
  | { is: "note"; kind: string; title: string; blocks: Block[] };

/** The anchor VitePress gives a heading. */
export const anchor = (text: string) =>
  text
    .toLowerCase()
    .replace(/[`*']/g, "")
    .replace(/[^\p{L}\d]+/gu, "-")
    .replace(/^-|-$/g, "")
    .replace(/^(\d)/, "_$1");

const cells = (line: string) =>
  line
    .trim()
    .replace(/^\||\|$/g, "")
    .split("|")
    .map((c) => c.trim());

export function parse(markdown: string): Block[] {
  // The lines between --- at the top are for the website: its titles and descriptions.
  const lines = markdown
    .replaceAll("\r\n", "\n")
    .replace(/^---\n.*?\n---\n/s, "")
    .split("\n");
  const out: Block[] = [];
  let i = 0;
  const take = (test: (line: string) => boolean) => {
    const from = i;
    while (i < lines.length && test(lines[i] ?? "")) i++;
    return lines.slice(from, i);
  };
  while (i < lines.length) {
    const line = lines[i] ?? "";
    const heading = /^(#{1,4}) (.+)$/.exec(line);
    const picture = /^!\[(.*?)\]\((.+?)\)$/.exec(line.trim());
    const note = /^::: (\w+) ?(.*)$/.exec(line);
    if (!line.trim() || line.startsWith("<!--")) i++;
    else if (heading) {
      const text = heading[2] ?? "";
      out.push({ is: "heading", level: heading[1]?.length ?? 1, text, id: anchor(text) });
      i++;
    } else if (picture) {
      out.push({ is: "picture", alt: picture[1] ?? "", src: picture[2] ?? "" });
      i++;
    } else if (note) {
      i++;
      const inside = take((l) => l.trim() !== ":::");
      i++;
      out.push({
        is: "note",
        kind: note[1] ?? "",
        title: note[2] ?? "",
        blocks: parse(inside.join("\n")),
      });
    } else if (line.startsWith("|")) {
      const rows = take((l) => l.startsWith("|")).map(cells);
      out.push({ is: "table", rows: rows.filter((r) => !r.every((c) => /^:?-+:?$/.test(c))) });
    } else if (/^(-|\d+\.) /.test(line)) {
      const ordered = !line.startsWith("-");
      const mark = ordered ? /^\d+\. / : /^- /;
      out.push({
        is: "list",
        ordered,
        items: take((l) => mark.test(l)).map((l) => l.replace(mark, "")),
      });
    } else {
      const text = [line];
      i++;
      text.push(...take((l) => !!l.trim() && !/^(#|\||- |\d+\. |:::|!\[)/.test(l)));
      out.push({ is: "text", text: text.join(" ") });
    }
  }
  return out;
}

const pages = (folder: string, order: string[], prefix: string) =>
  order.flatMap((name) => {
    const text = TEXTS[`../../../docs/${folder}/${name}.md`];
    if (text === undefined) return [];
    const [title, ...blocks] = parse(text);
    const slug = prefix + name;
    return [{ slug, title: title?.is === "heading" ? title.text : slug, blocks }];
  });

export const MANUAL = pages("manual", ORDER, "");
export const LEGAL = pages("legal", ["terms", "privacy", "organization", "credits"], "legal/");

/** Where a link in the manual goes: a page and heading of it, or a website. */
export function target(href: string): { slug: string; id: string } | { url: string } {
  const own = /^\/manual\/(\w*)(?:#(.+))?$/.exec(href);
  if (own) return { slug: own[1] || "index", id: own[2] ?? "" };
  const legal = /^\/(legal\/\w+)(?:#(.+))?$/.exec(href);
  if (legal) return { slug: legal[1] ?? "", id: legal[2] ?? "" };
  return { url: href.startsWith("/") ? `https://felexion.github.io/orgfin${href}` : href };
}

type Follow = (href: string) => void;

function inline(text: string, follow: Follow): ReactNode[] {
  return text.split(/(\*\*.+?\*\*|`.+?`|\[.+?\]\(.+?\))/).map((part, i) => {
    const link = /^\[(.+)\]\((.+)\)$/.exec(part);
    if (link)
      return (
        <button type="button" key={i} className="link" onClick={() => follow(link[2] ?? "")}>
          {link[1]}
        </button>
      );
    if (/^\*\*.+\*\*$/.test(part)) return <b key={i}>{inline(part.slice(2, -2), follow)}</b>;
    if (/^`.+`$/.test(part)) return <code key={i}>{part.slice(1, -1)}</code>;
    return part;
  });
}

const COLORS: Record<string, string> = { warning: "yellow", danger: "red" };
const TITLES: Record<string, string> = {
  warning: "Take care",
  danger: "Important",
  info: "Note",
  tip: "Tip",
};

export function Blocks({ blocks, follow }: { blocks: Block[]; follow: Follow }) {
  return blocks.map((b, i) => <One key={i} block={b} follow={follow} />);
}

function One({ block: b, follow }: { block: Block; follow: Follow }): ReactNode {
  switch (b.is) {
    case "heading":
      return b.level <= 2 ? <h3 id={b.id}>{b.text}</h3> : <h4 id={b.id}>{b.text}</h4>;
    case "text":
      return <p>{inline(b.text, follow)}</p>;
    case "list": {
      const items = b.items.map((t, n) => <li key={n}>{inline(t, follow)}</li>);
      return b.ordered ? <ol>{items}</ol> : <ul>{items}</ul>;
    }
    case "picture": {
      const src = PICTURES[`../../../docs/public${b.src}`];
      return src && <img src={src} alt={b.alt} loading="lazy" />;
    }
    case "table":
      return (
        <Table withTableBorder>
          <Table.Thead>
            <Table.Tr>
              {b.rows[0]?.map((c, n) => (
                <Table.Th key={n}>{inline(c, follow)}</Table.Th>
              ))}
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {b.rows.slice(1).map((r, n) => (
              <Table.Tr key={n}>
                {r.map((c, k) => (
                  <Table.Td key={k}>{inline(c, follow)}</Table.Td>
                ))}
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      );
    case "note":
      return (
        <Alert color={COLORS[b.kind] ?? "gray"} title={b.title || TITLES[b.kind]}>
          <Blocks blocks={b.blocks} follow={follow} />
        </Alert>
      );
  }
}
