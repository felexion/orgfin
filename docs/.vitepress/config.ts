// SPDX-License-Identifier: GPL-3.0-or-later
import { defineConfig } from "vitepress";

const repo = "https://github.com/felexion/orgfin";

export default defineConfig({
  // The project's address on GitHub Pages: felexion.github.io/orgfin
  base: "/orgfin/",
  lang: "en",
  title: "OrgFin",
  description:
    "Installation, documentation and user manual of OrgFin, the offline books for a student organization's treasurer.",
  cleanUrls: true,
  lastUpdated: true,
  head: [["link", { rel: "icon", type: "image/png", href: "/orgfin/icon.png" }]],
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
          { text: "Update or uninstall", link: "/installation/update" },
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
          { text: "Enrollment", link: "/manual/enrollment" },
          { text: "Events and fines", link: "/manual/fines" },
          { text: "Promissory notes and clearance", link: "/manual/notes" },
          { text: "Income and deposits", link: "/manual/income" },
          { text: "Projects and the plan", link: "/manual/projects" },
          { text: "Resolutions and budgets", link: "/manual/budgets" },
          { text: "Expenses and the DV", link: "/manual/expenses" },
          { text: "Liquidation", link: "/manual/liquidation" },
          { text: "Petty cash", link: "/manual/petty" },
          { text: "Cash and passbook", link: "/manual/counts" },
          { text: "Receipt booklets", link: "/manual/booklets" },
          { text: "Statements", link: "/manual/statements" },
          { text: "Deadlines and the calendar", link: "/manual/calendar" },
          { text: "End a semester or school year", link: "/manual/semesters" },
          { text: "Backup and restore", link: "/manual/backup" },
          { text: "Settings", link: "/manual/settings" },
          { text: "Fix a problem", link: "/manual/problems" },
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
