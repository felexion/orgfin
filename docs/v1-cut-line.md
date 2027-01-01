---
title: "Release plan up to version 1.0"
description: "Which screens and documents ship in each OrgFin release up to version 1.0, and the reasons for the order."
---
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

Known gap: an expense can be released but not yet liquidated in the app. (Built in v0.2.0-alpha.)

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
- Deposit reminder after the enrollment period. (Built in v0.3.0-alpha.)

## v0.3.0: everything a full school year needs

Planned on December 24, 2026. It ships in parts, each as its own test version. From the beta on, features are frozen: only fixes go in until v1.0.

1. **Small fixes, lists and legal** (`v0.3.0-alpha.1`, built): the leftover budget returns when an expense closes; any number of courses with their own tracks; lists that sort by any column; search for receipts, notes and events; terms, privacy notices, a checklist and licenses inside the app; a copy of one member's data and removal of a former member's details.
2. **Closing a semester** (`v0.3.0-alpha.2`, built): a checklist, leftover balances to Funds from the Previous Semester, and the next semester's setup. Old semesters stay readable. Unpaid notes and fines stay with the member.
3. **Spending** (`v0.3.0-alpha.3`, built): reimbursements with a Reimbursement Expense Receipt and an Acknowledgement Receipt, spending above the release with a second DV, and petty cash with vouchers.
4. **Cash and statements** (`v0.3.0-alpha.4`, built): cash counts on any day, bank reconciliation, bank interest and charges, a receipt booklet tracker, and the Statement of Cash Flows and Fund Movement Report for any dates. Also here: semesters and school years that end when the treasurer says so, with no planned date.
5. **Reports** (`v0.3.0-alpha.5`, built): the development plan with its printed form, budget against actual for each project, an audit packet for each resolution, and a filled-in report for meetings.
6. **Turnover and deadlines** (`v0.3.0-alpha.6`, built): turning over to the next officers with a printed report, a calendar of deadlines with `.ics` export, and reminders that open their record.
7. **App** (`v0.3.0-alpha.7`, built): updates that install themselves when you allow it, and macOS and Linux builds, best effort.
8. **Changing banks** (`v0.3.0-alpha.8`, built, added on December 29, 2026): places can be renamed, an empty bank account can be closed and reopened, and the manual says how to move to another bank.
9. **The beta** (`v0.3.0-beta.1`, built, planned on December 29, 2026): transfers between funds by resolution, a notice of new versions after signing in, a reminder to save backups, and fixes from an audit of the alpha. The Linux builds are dropped, because no treasurer who uses OrgFin has Linux.
10. **Fixes to the beta** (`v0.3.1-beta.1`, built, planned on December 31, 2026): fixes from two audits of the beta. Nothing new is added.

Closing a semester, turnover, the calendar, the privacy tools, the updater, and the macOS and Linux builds were planned for v1.0 before.

## v1.0

The beta becomes 1.0.0 after a treasurer has used it for one real enrollment and closed one real semester with it, and the problems found are fixed. Nothing else is added.

Not in 1.0.0: an offline installer that includes WebView2.

Built early, in v0.3.0-beta.1: fund transfers by resolution with exact amounts for each fund.

Built early, in v0.2.0-alpha: the import of old notes, notes for fines, the clearance check and the outstanding-balances list.

## After v1.0

- CASO-inspired alternative template pack and the supporting documents (canvass sheet, itinerary of travel, certification of expenses not requiring receipts, transportation receipt, meal attendance, receiving forms, donation acknowledgement).
- A screen for building and importing custom template packs.
- Anything that needs approval chains other than the JITS chain.

## Why this order

The alpha proves the part a wrong number would hurt most: the cash check, the multi-fund release and the documents that people sign. Enrollment comes next because it has a hard date. Liquidation and reports come after because paper covers them for a few weeks without risk, while a broken enrollment day can't be redone.
