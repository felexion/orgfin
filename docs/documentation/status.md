---
title: "Features, limits and what is not built yet"
description: "What OrgFin can do today, what is not built yet, and the limits to know before a student organization relies on it."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# What is built, what is next

OrgFin is at `v0.3.0-beta.1`. It has every feature planned for version 1.0.0, and gets only fixes until then. Keep your paper records beside it.

## Working now

- Setup of one organization, its officers, funds, places and paper
- Opening balances, income, deposits and withdrawals
- Moving to another bank in the middle of a semester: places can be renamed, and an empty bank account closed
- The development plan, by committee, with its printed form
- Transfers between funds by resolution
- Resolutions, projects and budgets, and budget against actual for each project
- An audit packet for each resolution: one PDF with all its papers in order
- Expenses from proposal to released cash, with a printed DV, and a list of every DV
- Receipts, cash returns and liquidation reports, up to adoption and closing
- Reimbursements, with a Reimbursement Expense Receipt, and an Acknowledgement Receipt for sellers who can't issue an official one
- Payments for spending above the release, with their own resolution and DV
- Petty cash, with numbered vouchers and a refill reminder
- Cash counts on any day, passbook checks, and bank interest, tax and charges
- A list of receipt booklets, with the next number, skipped numbers and a reminder when they are nearly used up
- The Statement of Cash Flows and the Fund Movement Report for any dates, with notes made from the records
- The Treasurer's Report for a meeting, already filled in
- One numbering pattern for every document
- Any number of courses, each with its own tracks
- Enrollment sessions, members, fees, full and partial payments, and receipt corrections
- Events, attendance and fines, with collection, waivers and an import from Excel
- Promissory notes for fees and fines, with on-time and late payments, and an import of old notes from Excel
- Clearances, statements of what a member owes, and the list of all balances
- Summary of Collection of each enrollment session
- Member list for the Secretary General, as Excel or PDF
- A copy of one member's data, removal of a former member's details, and a privacy notice for members
- Lists that sort by any column, and a search for members, receipts, notes, events and documents
- Ending a semester or a school year, with a checklist, a last cash count and the setup of the next one. Their end dates don't have to be known in advance. Closed semesters can be read and printed
- Turning over to new officers, with a printed Turnover Report and the steps for handing over the books
- A calendar of deadlines and meetings, a list of what is due this week, and an `.ics` file for a phone
- Files attached to resolutions, expenses and petty cash vouchers
- Sign-in, encrypted backups and restore, and a reminder when you have not saved a backup for 14 days
- The user manual, terms, privacy notice and licenses inside the app, and a notice when a newer version is out, which installs it when you agree
- A build for macOS, best effort. It is started on GitHub's machines, and no treasurer has tried it yet
- Light and dark themes, with the organization's logo and accent color

## Not built yet

Nothing more is planned before 1.0.0. An offline installer that includes WebView2, and encrypting the books on the computer, are planned without a version.

Versions and their order can change. The [release plan](/v1-cut-line) has the full list and the reasons.

## Limits worth knowing

- **One semester at a time.** The next semester opens when the current one closes, and a closed one can't change again.
- **Windows and macOS only.** There are no builds for Linux.
- **One organization** for each set of books, and one username.
- **One computer at a time.** The books don't sync. Two laptops at the enrollment table would make two separate sets of books.
- **No receipts from the app.** Receipts are still written in the booklet. OrgFin records their numbers.

## Report a problem

Open an [issue on GitHub](https://github.com/felexion/orgfin/issues). Issues are public, so leave out names, student IDs, amounts from your real books and backup files. Use [practice books](/installation/build#practice-books) to show what happened. Report a security problem [privately](https://github.com/felexion/orgfin/security/policy).
