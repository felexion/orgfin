// SPDX-License-Identifier: GPL-3.0-or-later
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { defineConfig, type HeadConfig } from "vitepress";

const repo = "https://github.com/felexion/orgfin";
const site = "https://felexion.github.io/orgfin/";

/** The one address of a page, without .html, as the sitemap has it. */
const address = (file: string) => site + file.replace(/(^|\/)index\.md$|\.md$/, "$1");

// Search results show the title and the description, so no two pages share them.
const taken = new Map<string, string>();
const own = (what: string, text: string, page: string) => {
  const other = taken.get(what + text);
  if (!text || (other && other !== page))
    throw new Error(`${page}: ${text ? `same ${what} as ${other}` : `no ${what}`}`);
  taken.set(what + text, page);
};

/** The pages of the single text file that people can give to an AI assistant. */
const TOLD = /^\/(manual\/(?!assistant)\w*|installation\/(update)?|documentation\/(data|status)?)$/;

/** A page as plain Markdown: no title lines, comments or pictures, and full addresses. */
const plain = (folder: string, link: string) => {
  const file = `${link.slice(1)}${link.endsWith("/") ? "index" : ""}.md`;
  const text = readFileSync(join(folder, file), "utf8")
    .replace(/^---\n.*?\n---\n/s, "")
    .replace(/^(<!--.*-->|!\[.*)\n/gm, "")
    .replace(/\]\(\//g, `](${site}`)
    .replace(/\]\(\.\//g, `](${site}installation/`)
    .replace(/\]\(#/g, `](${address(file)}#`)
    .replace(/\n{3,}/g, "\n\n");
  return `Page: ${address(file)}\n\n${text.trim()}\n`;
};

export default defineConfig({
  // The project's address on GitHub Pages: felexion.github.io/orgfin
  base: "/orgfin/",
  lang: "en",
  title: "OrgFin",
  titleTemplate: ":title | OrgFin",
  cleanUrls: true,
  lastUpdated: true,
  head: [["link", { rel: "icon", type: "image/png", href: "/orgfin/icon.png" }]],
  sitemap: { hostname: site },
  transformHead({ page, title, pageData }) {
    if (page === "404.md") return;
    const { description = "" } = pageData.frontmatter;
    own("title", title, page);
    own("description", description, page);
    const property = (name: string, content: string): HeadConfig => [
      "meta",
      { property: `og:${name}`, content },
    ];
    return [
      ["link", { rel: "canonical", href: address(page) }],
      property("site_name", "OrgFin"),
      property("type", "website"),
      property("url", address(page)),
      property("title", title),
      property("description", description),
      property("image", `${site}share.png`),
      property("image:width", "1200"),
      property("image:height", "630"),
      property("image:alt", "OrgFin, Student Organization Finances Assistant"),
      ["meta", { name: "twitter:card", content: "summary_large_image" }],
    ];
  },
  buildEnd({ srcDir, outDir, site: { themeConfig } }) {
    const parts: { items: { link: string }[] }[] = themeConfig.sidebar;
    const links = parts.flatMap((p) => p.items.map((i) => i.link)).filter((l) => TOLD.test(l));
    const cargo = readFileSync(join(srcDir, "../Cargo.toml"), "utf8");
    const version = /^version = "(.+)"$/m.exec(cargo)?.[1];
    if (!version) throw new Error("Cargo.toml has no version");
    const about = `# The OrgFin manual in one file

OrgFin is a free, offline desktop app for the treasurer of a student organization. This file has its installation guide, its user manual and how it keeps the books, for version ${version}. The same pages, with pictures, are at ${site}. Something that is not described here may not exist in OrgFin.
`;
    const pages = links.map((l) => plain(srcDir, l));
    writeFileSync(join(outDir, "orgfin-manual.txt"), [about, ...pages].join("\n---\n\n"));
  },
  markdown: {
    config(md) {
      const fence = md.renderer.rules.fence;
      md.renderer.rules.fence = (tokens, i, ...rest) =>
        tokens[i].info.trim() === "mermaid"
          ? `<Diagram code="${encodeURIComponent(tokens[i].content)}" />`
          : (fence?.(tokens, i, ...rest) ?? "");
    },
  },
  // Mermaid, which draws the diagrams, is loaded only on pages that have one.
  vite: { build: { chunkSizeWarningLimit: 1500 } },
  themeConfig: {
    // The logotype is drawn by the stylesheet, in the text color.
    siteTitle: "OrgFin",
    nav: [
      { text: "Installation", link: "/installation/", activeMatch: "^/installation/" },
      {
        text: "Documentation",
        link: "/documentation/",
        activeMatch: "^/(documentation/|schema|v1-cut-line)",
      },
      { text: "User Manual", link: "/manual/", activeMatch: "^/manual/" },
      { text: "Legal", link: "/legal/terms", activeMatch: "^/legal/" },
    ],
    sidebar: [
      {
        text: "Installation",
        items: [
          { text: "Install OrgFin", link: "/installation/" },
          { text: "Update or uninstall OrgFin", link: "/installation/update" },
          { text: "Build from source", link: "/installation/build" },
        ],
      },
      {
        text: "Documentation",
        items: [
          { text: "How OrgFin keeps the books", link: "/documentation/" },
          { text: "Data, privacy and backups", link: "/documentation/data" },
          { text: "What is built, what is next", link: "/documentation/status" },
          { text: "Release plan in detail", link: "/v1-cut-line" },
          { text: "Database schema", link: "/schema" },
        ],
      },
      {
        text: "System diagrams",
        items: [
          { text: "Overview and structure", link: "/documentation/diagrams/" },
          { text: "Use cases", link: "/documentation/diagrams/use-cases" },
          { text: "Data flow", link: "/documentation/diagrams/data-flow" },
          { text: "Activities", link: "/documentation/diagrams/activities" },
          { text: "States and sequences", link: "/documentation/diagrams/states" },
          { text: "Entity relationships", link: "/documentation/diagrams/entities" },
        ],
      },
      {
        text: "User Manual",
        items: [
          { text: "Start here", link: "/manual/" },
          { text: "Set up the books", link: "/manual/setup" },
          { text: "Record enrollment payments", link: "/manual/enrollment" },
          { text: "Print the member list", link: "/manual/members" },
          { text: "Record attendance and collect fines", link: "/manual/fines" },
          { text: "Write a promissory note", link: "/manual/notes" },
          { text: "Print a Financial Clearance", link: "/manual/clearance" },
          { text: "Record income and bank deposits", link: "/manual/income" },
          { text: "Make the development plan", link: "/manual/projects" },
          { text: "Record a resolution and set a budget", link: "/manual/budgets" },
          { text: "Make an audit packet", link: "/manual/audit" },
          { text: "Make a Disbursement Voucher (DV)", link: "/manual/expenses" },
          { text: "Reimburse someone who already paid", link: "/manual/reimburse" },
          { text: "Make a liquidation report", link: "/manual/liquidation" },
          { text: "Set up and use petty cash", link: "/manual/petty" },
          { text: "Count the cash and check the passbook", link: "/manual/counts" },
          { text: "Track receipt booklets", link: "/manual/booklets" },
          { text: "Make a Statement of Cash Flows", link: "/manual/statements" },
          { text: "Make a Treasurer's Report", link: "/manual/meeting" },
          { text: "See deadlines on the calendar", link: "/manual/calendar" },
          { text: "End a semester or school year", link: "/manual/semesters" },
          { text: "Turn over to new officers", link: "/manual/turnover" },
          { text: "Back up and restore the books", link: "/manual/backup" },
          { text: "Move the books to another computer", link: "/manual/move" },
          { text: "Change the settings", link: "/manual/settings" },
          { text: "Fix a problem", link: "/manual/problems" },
          { text: "Error messages", link: "/manual/messages" },
          { text: "Ask an AI assistant", link: "/manual/assistant" },
        ],
      },
      {
        text: "Legal",
        items: [
          { text: "Terms of Use", link: "/legal/terms" },
          { text: "Privacy Notice of the app", link: "/legal/privacy" },
          { text: "Data privacy checklist", link: "/legal/organization" },
          { text: "Credits and licenses", link: "/legal/credits" },
        ],
      },
    ],
    outline: { level: [2, 3] },
    search: { provider: "local" },
    socialLinks: [{ icon: "github", link: repo }],
    editLink: { pattern: `${repo}/edit/develop/docs/:path`, text: "Suggest a change to this page" },
    footer: {
      message:
        'Text and pictures: <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>. OrgFin itself: <a href="https://github.com/felexion/orgfin/blob/main/LICENSE">GPL-3.0-or-later</a>.',
      copyright: "© 2026 OrgFin contributors. Written with AI assistance.",
    },
  },
});
