<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# OrgFin v1 cut line

The schema in `crates/orgfin-db/migrations/` already covers everything through v1.0, and every migration is tested. What follows decides which screens and documents ship in which release. Nothing here changes a settled decision; it only orders the work.

## v0.1.0-alpha: target around January 1, 2027

A labeled pre-release, Windows only, for one treasurer to run alongside the paper process. The goal is one complete expense from resolution to released cash, with the strict cash check and a real DV.

In:

- **Setup wizard**: organization profile and short code, letterhead images, paper size and margins, academic year and current semester, officer roster, funds created from the JITS fund templates, locations (bank accounts, cash on hand, petty cash).
- **Opening balances** by fund and location, so a treasurer starting mid-year can enter what they inherited (for example Funds from the Previous Administration in the bank).
- **Resolutions** entered by hand, including which restricted funds a resolution authorizes.
- **Allocations by resolution**: allocate, reallocate and multi-fund, with the over-allocation warning.
- **Expense workflow up to release**: proposed, approved, DV issued, DV signed, cash withdrawn (or N/A for cash on hand), released. Contingency computed at 10%. DV blocked when any charged fund is short; warning when the project's allocation is short.
- **DV PDF through Typst**, with document numbering (`ORGFIN-SCS-DV-AY2627-001`), the data snapshot, void and reissue.
- **Simple income entry**: an amount, a category, a fund split typed by the treasurer, and a reference. This is a stopgap so funds can grow before Enrollment Mode exists.
- **Deposits and withdrawals** between locations.
- **Fund balances screen**: cash, allocated and unallocated per fund, and the balance of each location.
- **Encrypted backup and restore** (`.orgfin`, age passphrase, keychain, recovery sheet), automatic backup before restore and before migration, integrity and books-balance check before every backup.
- **Windows NSIS installer**, unsigned, standard variant.

Out of the alpha, on purpose: receipts and liquidation, cash returns, everything in Enrollment Mode, promissory notes, reports, semester close, macOS and Linux builds, the updater, the docs site.

Known gap: an expense can be released but not yet liquidated in the app, so receipts and the liquidation report stay on paper until v0.3. (Built in v0.2.0-alpha.)

## v0.2.0-alpha: enrollment days, files and the new look

- **Enrollment sessions**: Day 1 to 4 for 1st to 4th years, Day 5 for late and irregular students. Start, pause, resume, end with expected against counted cash, then start the next one. An ended session stays ended.
- **Members and fees**: member registry with a short RA 10173 notice, the semester's fees split into funds, fixed once a member pays.
- **Payments**: full, or at least 40% first (a partly paid student is a confirmed member), booklet receipt numbers with skipped and repeated numbers flagged, corrections by reversal, spoiled receipts.
- **Member list export** for the Secretary General, as Excel or a PDF to sign, for one session or the semester. No amounts.
- **Attached files** on resolutions and expenses (PDF, PNG, JPEG), included in backups. This brings forward the photo part of v0.3's expense receipts.
- **Sign-in** at every launch and a splash window. The database is not encrypted yet.
- **New look**: neutral light and dark themes, its own title bar, sidebar, search, and each organization's logo and accent color.

Added to v0.2.0-alpha later, some of it brought forward from v0.3 and v1.0:

- **Sidebar in parts**, with Members, Disbursement Vouchers, Liquidation Reports and Help as pages.
- **Liquidation**: receipts with quantity, cost and date checks, cash returns with a Cash Return Receipt, the Liquidation Report, adoption and closing.
- **Payment desk** on the session page, a checklist before the first session, and a count by bill and coin at the end.
- **One numbering pattern** for every document, and a small "Generated with OrgFin" line on each page.
- **The manual under Help**, and a manual check for updates.
- **Events and fines**, brought forward from v1.0: attendance, collection with a booklet receipt, waivers, and an import of the Excel fines sheet.
- **Promissory notes and clearance**: notes for fees and fines, on-time and late payments, an import of old notes from Excel, the Financial Clearance and the list of balances.
- **Summary of Collection** PDF for each enrollment session.

`v0.2.0-alpha.1` is the first version published for testers. The rest follows in later test versions.

## v0.2: the rest of Enrollment Mode

Needed before the next enrollment opens. This is the busiest day of the treasurer's semester, so it ships on its own once it has been tried on a full mock session.

- Promissory notes: 40% minimum, cap from expected headcount, one-month default due date, PN PDF, Promissory Mode with on-time and late routing. (Built in v0.2.0-alpha.)
- Summary of Collection PDF at session close. (Built in v0.2.0-alpha.)
- Deposit reminder after the enrollment period.

## v0.3: Reimbursements and reports

- Reimbursement Expense Receipt, Acknowledgement Receipt, closeout of the allocation.
- Reimbursement-first and supplemental expenses.
- Petty cash: funding by resolution, Petty Cash Vouchers.
- Development plan entry and PDF, budget against actual per project.
- Statement of Cash Flows for any date range (semester and quarter presets), with generated notes and the bank and cash reconciliation.
- Bank adjustments (interest, withholding tax).

## v1.0

- Semester close and the turnover export (rolls into Funds from the Previous Administration, handover PDF with unpaid notes, unliquidated expenses and booklet status, new backup passphrase).
- Spreadsheet import with the JITS promissory sheet preset. (Built early, in v0.2.0-alpha.)
- Fines notes: a promissory note for fines. (Built early, in v0.2.0-alpha, like the rest of fines.)
- Clearance check, numbered Financial Clearance, outstanding-balances list for the President. (Built early, in v0.2.0-alpha.)
- Calendar of financial deadlines with `.ics` export.
- Privacy tools: per-member data export, anonymization after the retention period.
- Tauri updater (opt-in) with Philip's signing key; offline WebView2 installer.
- macOS and Linux builds from CI, best effort.
- Fund transfers by resolution with exact per-fund amounts.

## After v1.0

- CASO-inspired alternative template pack and the supporting documents (canvass sheet, itinerary of travel, certification of expenses not requiring receipts, transportation receipt, meal attendance, receiving forms, donation acknowledgement).
- A screen for building and importing custom template packs.
- Anything that needs approval chains other than the JITS chain.

## Why this order

The alpha proves the part a wrong number would hurt most: the cash check, the multi-fund release and the documents that people sign. Enrollment comes next because it has a hard date. Liquidation and reports come after because paper covers them for a few weeks without risk, while a broken enrollment day can't be redone.
