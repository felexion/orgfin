// SPDX-License-Identifier: GPL-3.0-or-later
// Draws the entity relationship diagrams from the migrations themselves, so
// they can't say something the database doesn't. After a new migration, run
// `pnpm entities`. The build runs it with --check and fails if they differ.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";

const PAGE = new URL("../documentation/diagrams/entities.md", import.meta.url);
const MIGRATIONS = new URL("../../crates/orgfin-db/migrations/", import.meta.url);

/** Every table is in exactly one area. */
const AREAS = {
  organization:
    "org academic_year semester officer_role officer semester_closing semester_cash_count turnover",
  funds: "fund_template fund location income_category income_category_split",
  members: "course track member enrollment enrollment_charge fee_item fee_part fee_activity",
  sessions:
    "enrollment_session enrollment_session_collector session_cash_count collection_receipt payment receipt_booklet",
  notes: "fine_event fine promissory_note promissory_note_fine",
  plan: "committee project project_budget_line dev_plan plan_share resolution resolution_authorized_fund allocation_entry allocation_line petty_cash_funding",
  spending: "expense expense_line expense_fund_share expense_receipt petty_cash_voucher record_file",
  journal: "journal_entry journal_line bank_adjustment cash_check cash_check_piece cash_check_pending",
  documents:
    "attachment doc_type doc_sequence document page_setup period_statement meeting audit_log",
};
/** The main records, without their columns. */
const OVERVIEW =
  "academic_year semester fund location member enrollment promissory_note fine payment project resolution allocation_entry allocation_line expense petty_cash_voucher journal_entry journal_line".split(
    " ",
  );

const db = new DatabaseSync(":memory:");
for (const file of readdirSync(MIGRATIONS).sort()) {
  db.exec(readFileSync(new URL(file, MIGRATIONS), "utf8"));
}
const rows = (sql) => db.prepare(sql).all();

const tables = new Map(
  rows(
    "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY rowid",
  ).map(({ name }) => {
    const unique = rows(`PRAGMA index_list("${name}")`)
      .filter((i) => i.unique && !i.partial)
      .map((i) => rows(`PRAGMA index_info("${i.name}")`).map((c) => c.name));
    const info = rows(`PRAGMA table_info("${name}")`);
    const key = info.filter((c) => c.pk).map((c) => c.name);
    const single = [...unique, key].filter((u) => u.length === 1).map((u) => u[0]);
    const parents = new Map(
      rows(`PRAGMA foreign_key_list("${name}")`).map((f) => [f.from, f.table]),
    );
    const columns = info.map((c) => ({
      name: c.name,
      type: c.type.toLowerCase() || "any",
      key: key.includes(c.name),
      optional: !c.notnull && !c.pk,
      single: single.includes(c.name),
      parent: parents.get(c.name),
    }));
    return [name, columns];
  }),
);

const drawn = Object.values(AREAS).flatMap((names) => names.split(" "));
const wrong = [
  ...[...tables.keys()].filter((t) => !drawn.includes(t)).map((t) => `${t} is in no area`),
  ...drawn.filter((t, i) => !tables.has(t) || drawn.indexOf(t) !== i).map((t) => `${t} is wrong`),
];
if (wrong.length) throw new Error(wrong.join("\n"));

function relations(names) {
  return names.flatMap((name) =>
    tables
      .get(name)
      .filter((c) => names.includes(c.parent))
      .map((c) => {
        const parent = c.optional ? "|o" : "||";
        const child = c.single ? "o|" : "o{";
        return `    ${c.parent} ${parent}--${child} ${name} : "${c.name.replace(/_id$/, "")}"`;
      }),
  );
}

function entity(name) {
  const lines = tables.get(name).map((c) => {
    const keys = [c.key && "PK", c.parent && "FK", c.single && !c.key && "UK"].filter(Boolean);
    const note = [c.parent && `to ${c.parent}`, c.optional && "optional"].filter(Boolean);
    return `        ${[c.type, c.name, keys.join(", "), note.length ? `"${note.join(", ")}"` : ""].filter(Boolean).join(" ")}`;
  });
  return [`    ${name} {`, ...lines, "    }"];
}

const block = (lines) => ["```mermaid", "erDiagram", ...lines, "```"].join("\n");
const drawings = { overview: block(relations(OVERVIEW)) };
for (const [area, names] of Object.entries(AREAS)) {
  const list = names.split(" ");
  drawings[area] = block([...relations(list), ...list.flatMap(entity)]);
}

const before = readFileSync(PAGE, "utf8").replaceAll("\r\n", "\n");
let after = before;
for (const [name, drawing] of Object.entries(drawings)) {
  const place = new RegExp(`(<!-- draw ${name} -->\n)[^]*?(<!-- end -->)`);
  if (!place.test(after)) throw new Error(`entities.md has no place for ${name}`);
  after = after.replace(place, (_, start, end) => `${start}${drawing}\n${end}`);
}
if (process.argv.includes("--check")) {
  if (after !== before) {
    throw new Error("The entity diagrams don't match the migrations. Run `pnpm entities` in docs.");
  }
} else {
  writeFileSync(PAGE, after);
}
