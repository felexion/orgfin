---
title: "Database schema"
description: "How the OrgFin SQLite database is designed: its migrations, tables, ledger rules and the tests behind them."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# OrgFin database schema

The schema lives in `crates/orgfin-db/migrations/` as ordered SQL scripts. The `orgfin-db` crate embeds them, runs them on open, and refuses a database whose `user_version` is newer than it knows. A script that has shipped in a tagged release is never edited; changes go in a new script. The [entity relationship diagrams](/documentation/diagrams/entities) show every table and are drawn from these scripts.

| Script | Contents |
|---|---|
| `0001_core.sql` | org, academic years, semesters, officers, fund templates, funds, locations, documents and numbering, page setup, resolutions, development plan, projects, allocations, expenses, the journal, petty cash vouchers, expense receipts, audit log, balance views |
| `0002_collections.sql` | promissory note policy per semester, members, income categories, fee schedule, enrollment sessions and ledger, fines, promissory notes, booklet receipts, payments, enrollment views |
| `0003_enrollment_mode.sql` | enrollment day, date, pause and expected cash on a session; payments only while a session runs; files attached to resolutions and expenses (`record_file`); the organization's accent color and theme |
| `0004_neutral_accent.sql` | moves books opened with an early 0.2.0-alpha build from its green accent to the neutral default |
| `0005_liquidation.sql` | one number pattern for every document type, the member list as a numbered document, the Cash Return Receipt on an expense |
| `0006_fines.sql` | attendance on `fine`: present, missed, or NULL for a blank cell; the date of a waiver; a paid or promised fine can't change; the income category of fines |
| `0007_notes.sql` | the income category of notes; the Statement of Account and Outstanding Balances documents; when and why a note was voided; one unpaid new note per kind, old notes aside; a fine is on one note in force; the pieces of each bill and coin at session end |
| `0008_members.sql` | courses and their tracks, on the member and on each enrollment; the expense behind a budget returned at closing; who members ask about their data and how long it is kept; the Member Data and Member Privacy Notice documents; taking a former member's details out of the stored text of issued documents |
| `0009_closing.sql` | when each semester was closed, by whom and how much moved on; the last cash count of each place; locks on the records of a closed semester; opening balances only in the first semester |
| `0010_spending.sql` | additional payments that follow their parent expense's stage, one open at a time; the RER of an expense; the vendor and AR of a receipt line; locks on paid receipts and on issued petty cash vouchers; one petty cash project per semester, the refill reminder, and the cash entry behind each refill; files on a petty cash voucher |
| `0011_statements.sql` | whether a bank adjustment is interest, tax or a charge; cash counts and passbook checks, which can be removed but not changed, with the bills and coins and the entries the passbook did not show yet; receipt booklets; the Fund Movement Report document, and the days each issued statement covers; a planned end of a semester or academic year is optional |
| `0012_plan.sql` | the funds each planned project charges and its computed contingency; the printed development plan; locks on an adopted plan and on a closed semester's plan; the Treasurer's Report document and the meeting it was for |
| `0013_turnover.sql` | the Turnover Report document, the turnover that ended a semester and the day its handover was finished; meetings on the calendar |
| `0014_receipt_items.sql` | receipts with several items, the DV line each item was spent on, and what was paid with someone's own money; the other proponents of an expense |

## The model in five rules

1. **Money is whole centavos** in INTEGER columns. PHP 9,281.80 is `928180`.
2. **Every peso has a fund and a location.** A journal line carries a fund, a location, or both. Income and disbursements carry both. Deposits and withdrawals carry only locations, so fund balances don't move. Fund transfers carry only funds, so location balances don't move.
3. **Every entry balances**: the sum of its fund lines equals the sum of its location lines. So the total of all funds always equals the total of all locations, and `ledger::books_difference` must return zero.
4. **Balances are sums, never stored.** `fund_balance`, `location_balance`, `project_fund_remaining` and `fund_allocation` are views.
5. **History is append-only.** Triggers refuse UPDATE and DELETE on the journal, payments, allocations and the audit log. A mistake in the journal is undone by a reversal (storno) and, if needed, a replacement entry; see Corrections below. An issued document can only be voided (keeping its number) or get its PDF attached once. A closed semester refuses new entries.

## Normalization

The schema is in third normal form. Every non-key column depends on the key, the whole key, and nothing but the key, with two kinds of exception, both listed here. Nothing else repeats a fact stored elsewhere.

**Derived, not stored.** These were columns in the first draft and are now computed:

| Value | Derived from | Where |
|---|---|---|
| Expense stage | which milestone date or document is filled in; CHECKs keep the milestones in order | view `expense_status` |
| Project an entry spends for | the entry's expense, or the petty cash voucher that points at it, or the entry it reverses | view `journal_entry_project` |
| Semester of an expense or petty cash voucher | its project | join through `project` |
| Fine amount | missed sign-in and sign-out × the event's rate, zero if waived or not recorded | view `fine_due`; the rate locks once attendance exists |
| Booklet receipt serial | the receipt number, when it is all digits | generated column `collection_receipt.serial` |
| Numbers used, skipped and left in a booklet | receipts with a number in its range, dated while it was in use | `booklets::booklets` |
| Whether a cash count still holds | no entry moved money in that place after it, by id and by date | `checks::standing` |
| Session collectors | one row per officer (was a comma list, a 1NF breach) | table `enrollment_session_collector` |

**Historical snapshots.** These copy a value on purpose. Each records what was true when something was printed, charged or set up, so a later edit to the source must not change it.

| Column | Copy of | Why it stays |
|---|---|---|
| `fund.code`, `name`, `role`, `restricted` | `fund_template` | Funds are recreated each semester. Renaming a template must not rename last semester's funds. |
| `enrollment_charge.amount` | the fee item's total | The charge as made. The schedule locks once used, but the record should not depend on that. |
| `enrollment.year_level`, `course_id`, `track_id` | `member` | The member's standing that semester, a different fact from their current standing. |
| `collection_receipt.payer_name` | `member` name | What is written on the paper receipt; also covers payers who are not members. |
| `semester.pn_*` policy columns | the previous semester | The policy in force that semester. |
| `document.data_json`, `number` | everything printed | The signed document, frozen. A reprint uses this, never live data. |
| `expense_line` contingency amount | budget × contingency rate | The amount printed on the DV. |

**Kept copies, guarded.** These columns could be derived in some rows but are needed in others, or carry an index that the reports and rules rely on. A trigger refuses any row where the copy disagrees with its source, and the key columns cannot be changed afterwards.

| Column | Agrees with | Needed because |
|---|---|---|
| `journal_line.fund_id` | `fee_part.fund_id` when a fee part is named | Every balance is a sum over `fund_id`; most lines have no fee part. |
| `journal_line.payment_id` | must belong to the same entry | Links a line to what it paid for. |
| `promissory_note.member_id`, `semester_id` | the enrollment, on fee notes | Fines notes and imported notes have no enrollment, and the one-open-note index needs the member. |
| `enrollment.semester_id` | the session's semester | Enrollments outside a session still need a semester. |
| `collection_receipt.semester_id` | the entry's and the session's semester | Voided receipts have no entry. |
| `promissory_note.status` | its payments | The one-open-note index needs it. The database sets it to paid when payments reach the amount, and refuses a hand edit that disagrees. |
| `cash_check.expected` | the journal up to that day | What the books said when it was checked. A later entry must not change it. |
| `semester.status`, `document.status`, `collection_receipt.status` | `closed_at`, `voided_on`, `entry_id` | Guarded by CHECK constraints; the partial indexes and triggers read the status. |

## Who checks what

Balancing is necessary and not sufficient. An entry that sends T-shirt money to the Student Activities Fund, or splits a payment at the wrong ratio, still balances. So the books are guarded in three layers.

**1. The app sends intents, never journal lines.** `orgfin_db::postings` is the only public way to move money: `record_collection` (enrollment payments, promissory notes, fines on one booklet receipt), `record_other_income`, `transfer_cash`, `withdraw_for_expense`, `release_expense`, `complete_receipts`, `fund_transfer`, `bank_adjustment`, `close_semester`, `turnover`, `reverse_entry`, `correct_collection`, plus `opening_balance`, `enroll_member` and `issue_fee_note`. Each one reads the source records and builds the lines itself. `ledger::post_entry` and the entry types are crate-private, so no Tauri command can hand the ledger a finished list of lines.

The rules live in two modules:

- `rules`: pro rata with half-up rounding where the last non-zero part takes the remainder, the contingency line, and the promissory minimum (rounded up).
- `derive`: what each money event must post, from the records it refers to.

| Event | Lines derived from |
|---|---|
| Enrollment payment | pro rata over what is still outstanding on each fee part of the member's whole charge (fee plus optional items). Paying the balance in full gives each part its exact remainder. |
| Promissory note | late: all to the fund with role `overdue_promissory`. On time: a fee note pays its enrollment's outstanding parts; a fines note goes to role `fines`; an imported note splits by its fee / shirt / fines columns into roles `previous_semester`, `tshirt`, `fines`. Paid in full, once. |
| Fine | what is still due (`fine_due` minus payments), to role `fines`; refused if an open fines note covers it. |
| Other income | the category's `income_category_split` over this semester's funds; shares must total 100%. |
| Manual income (categories of kind `manual`) | nothing to derive from: the treasurer types the split. Each fund once, all amounts positive, one location, and the split adds up to the amount. Used in the alpha, before Enrollment Mode. |
| Bank withdrawal for a DV | the DV total, bank to Cash on Hand; DV must be signed; once. |
| Release | each `expense_fund_share` exactly, from Cash on Hand; shares must equal the DV lines; DV signed; once; must cite the expense's resolution. |
| Cash return | released minus receipts, pro rata over the fund shares. Spending more than was released needs a new resolution. |
| Semester close / turnover | every non-zero fund of the semester to zero, the total into the next semester's `previous_semester` (close) or `previous_administration` (turnover) fund. |
| Reversal | not derived by Rust: the database writes the mirror (see Corrections). |

A fee part whose semester has closed is paid into the current semester's fund made from the same template; the line still names the fee part, so `enrollment_part_paid` stays exact.

**2. `post_entry` derives the lines again and compares.** Before writing, it re-runs the same derivation for the entry's kind and refuses with `LedgerError::Misrouted` (expected lines vs got) if they differ in any fund, location, fee part or centavo. Kinds with no source record get shape rules instead: a cash transfer is one amount between two locations and touches no fund; a fund transfer touches no location and needs a resolution; a bank adjustment is one line on a bank and a fund; opening balances come before anything else in the semester (reversing a mistyped opening balance doesn't count, so it can be entered again). It also checks, as before:

- the entry balances, and each payment equals the sum of its lines;
- the semester is open and every fund belongs to it (close and turnover may also reach the next semester's funds);
- money leaving a restricted fund needs a resolution listed in `resolution_authorized_fund` for that fund;
- no touched location is closed (`location.active = 0`), not even by a reversal; the app closes only a bank account that holds nothing;
- after the write, no touched fund and no touched location is below zero (the strict cash check, which runs at release even if the UI skipped `check_dv_cash`); after a close, every fund of the semester is zero.

A refused entry is rolled back to a savepoint inside `post_entry`, so nothing of it stays in the caller's transaction.

`src/routing_tests.rs` plays a buggy caller: each test builds an entry that balances and passes every column constraint but is routed wrong (shirt money into SA, fee-only ratio on a fee-plus-shirt charge, a one-centavo shift between parts, a late note paid into fee parts, an on-time note dumped into Overdue, a fine into the Income Fund, a release split unlike the resolution, a release citing the wrong resolution, an oversized withdrawal, a cash return all to one fund, a close into an ordinary fund, a reversal that doesn't mirror). All are refused. With the re-derivation switched off, 10 of the 12 routing tests fail.

**3. Triggers hold when Rust is bypassed.** Raw SQL against the database file still can't:

- add lines to any entry but the one being posted (`journal_line_newest_entry_only`);
- put a fund line in another semester's fund, except for close and turnover (`journal_line_fund_semester`);
- take money out of a restricted fund without an authorizing resolution (`journal_line_restricted_fund`);
- name a fee part with a fund that is neither the part's fund nor, after its semester closed, the same template's current fund (`journal_line_fee_part_fund`);
- edit the fee schedule once a member is charged (`fee_item_locked`, `fee_part_locked_*`), charge anything but the item's total (`enrollment_charge_amount`), edit a charge, or drop one once payments exist;
- change a DV's lines or fund shares once it is issued (`expense_line_locked_*`, `expense_fund_share_locked_*`);
- add, edit or delete expense receipts once the liquidation report is issued (`expense_receipt_locked_*`);
- plus everything from before: bad dates, zero amounts, a line with neither fund nor location, a disbursement with no expense, a fund transfer with no resolution, edits to history, posting into a closed semester.

`ledger::check_dv_cash` runs the fund check before a DV is issued. `ledger::allocation_shortfalls` reports where a DV exceeds what remains allocated to the project. That one only warns, as decided.

## Corrections (storno)

Someone at the enrollment table will key PHP 1,000 as PHP 100, or pick the wrong member. Nothing is edited or deleted. The fix is a reversal plus, if needed, a replacement, and both stay visible and linked.

**Reversal.** `postings::reverse_entry(entry, date, reason, recorded_by)`.
- `journal_entry.reverses_entry_id` is UNIQUE, so an entry is reversed at most once. A reversal can't itself be reversed (trigger `journal_entry_reversal_target`). To undo a reversal, post the original transaction again.
- `reason` and `recorded_by` are required on a reversal (CHECK); `created_at` records when.
- The caller passes no lines. On insert, trigger `journal_entry_reversal_mirror` writes the mirror: one voiding payment per original payment (`payment.voids_payment_id`, UNIQUE, amount negated) and one line per original line, negated and pointing at the voiding payment. After that, `journal_line_reversal_generated` and `payment_reversal_generated` refuse anything added to the reversal, and `payment_void_matches` refuses a voiding payment that isn't the exact mirror on that reversal. The mirror is exact by construction, even through raw SQL.
- Effects follow from the payments: a voided note payment reopens the note, a voided fine payment makes the fine due again, a voided enrollment payment puts the amount back on each fee part.
- A reversal can't overdraw. If the money has already been spent or moved, the fund or location check refuses it.
- **Closed semesters.** A reversal posts in the semester that is open now. Location lines are mirrored as they are. Fund lines from a closed semester come back out of this semester's carried-forward fund (view `carry_fund`): Funds from the Previous Semester, or Funds from the Previous Administration if a turnover happened in between. That is where the closed semester's money went. Fee parts stay on the lines, so the enrollment's per-part view nets out. The closed semester's books are not touched.

**Correction.** `postings::correct_collection(original, corrected, reason, recorded_by)` reverses a booklet collection and records it as it should have been, in one savepoint. If the corrected collection is refused (an overpayment, say), the reversal is undone too. The new entry carries `replaces_entry_id`, and its receipt record carries `replaces_receipt_id`. Both keep the paper receipt's number. A replacement must be of the same kind as a reversed entry (trigger `journal_entry_replacement_target`). Other entry kinds are corrected by reversing them and posting the right intent again.

**How views treat the pairs.**
- Balance views (`fund_balance`, `location_balance`, `enrollment_balance`, `enrollment_part_paid`, `project_fund_spent`) sum every line and payment, so an original and its reversal net to zero. No filtering is needed or allowed there.
- `journal_entry_audit` lists every entry with its status (`active`, `reversed`, `reversal`, `replacement`), its links both ways (`reverses_entry_id` / `reversed_by_entry_id`, `replaces_entry_id` / `replaced_by_entry_id`), the reason and who recorded it.
- `hidden_pair` is true for an original and its reversal posted in the same semester. Transaction listings may leave such a pair out together, as a "hide corrected entries" toggle, and the totals don't change. A reversal posted in a later semester is never hidden. It shows in that semester as a prior-period correction, and the closed semester's report stays as it was printed.
- `collection_receipt_audit` gives each booklet receipt record a status (`active`, `reversed`, `replacement`, `void`). The duplicate-number check skips a replacement, which shares its original's number on purpose.

**A DV released by mistake: cancel and replace** (Philip, 2026-12-21).
- `postings::cancel_expense(expense, date, reason, recorded_by)` reverses the release and any cash return, voids the DV document (its number stays used), and sets `cancelled_on`, all in one savepoint. It is refused once receipts are recorded: money actually spent is liquidated, not cancelled.
- The milestone dates stay as they happened. Trigger `expense_cancel_guard` allows `cancelled_on` only when the expense's fund lines net to zero and its DV is void. A cancelled expense is final (`expense_cancelled_is_final`).
- Withdrawn cash stays in Cash on Hand until it is released again or deposited.
- `postings::replace_expense(cancelled)` creates a new expense under the same resolution and project. It copies the DV lines and fund shares, links back through `replaces_expense_id` (trigger `expense_replacement_target`), and starts unissued, so its lines can be corrected before the new DV.
- `expense.resolution_id` is unique among non-cancelled expenses (`expense_one_live_per_resolution`), so one resolution still has one live DV and one LR.
- A reversal carries its original's `expense_id` and `resolution_id` (trigger `journal_entry_reversal_links`), so per-expense sums include it.

## Allocations

Allocations are earmarks, not cash. `allocation_line` rows add (positive) or return (negative) an amount for a project in a fund. Kinds:

- `dev_plan`: the adopted development plan's project budgets, as one entry copied from `plan_share`. It can't be undone by itself. Reopening the plan posts its reversal, voids the printed plan and unlocks the budget lines; adopting it again posts a new entry.
- `allocate` / `reallocate`: by resolution. A multi-fund allocation is one entry with one line per fund.
- `petty_cash`: the petty cash resolution. The cash itself moves to the Petty Cash location with a `location_transfer` entry, and each PCV is a `petty_cash_spend` against the petty cash project. `petty_cash_funding` pairs the two entries, so they are undone together. The Petty Cash balance never falls under what is left of its budget.
- `closeout`: written automatically when an expense closes. It returns whatever the project didn't spend to the fund's unallocated balance. It needs no resolution because no new spending is authorized. `allocation_entry.expense_id` names the expense, once each. Opening books made with 0.2.0 writes the missing ones for expenses that are already closed.

A fund's unallocated balance is its cash minus what is still allocated to projects. It can go negative when the body allocates more than the fund holds; the app warns, and the cash check at release is what blocks.

## Pressure test 1: a resolution that draws on three funds

`crates/orgfin-db/tests/multi_fund.rs` replays it. Opening balances are 1st semester fee inflows for 360 members (MF 10,800.00, SA 73,800.00, P&P 28,800.00) plus PHP 100,000.00 in Funds from the Previous Administration, all in the bank.

| Step | What is written | Result |
|---|---|---|
| Resolution adopted | resolution; unplanned project; one `allocate` entry with three lines: MF 3,150.00, SA 3,415.30, P&P 2,716.50 | unallocated drops by each share |
| Expense | three budget lines totaling 8,438.00; contingency computed at 10% = 843.80; DV total 9,281.80; three `expense_fund_share` rows | DV total = shares total = resolution amount |
| DV issued | cash check passes; number `ORGFIN-SCS-DV-AY2627-001`; document snapshot lists all three fund shares | |
| Withdrawal | Bank −9,281.80, Cash on Hand +9,281.80, no fund lines | fund balances unchanged |
| Release | one entry, three lines, each fund charged its share from Cash on Hand | |
| Receipts | 8,690.00 spent | 591.80 to return |
| Cash return | pro rata to the three funds: 200.84 / 217.76 / 173.20 | net spent per fund sums to 8,690.00 |
| Close | `closeout` allocation returns 591.80 to unallocated | each fund's unallocated = its cash |

The same file also shows the DV refused when the Student Activities Fund holds only 3,000.00. `check_dv_cash` names the fund and the shortfall, and the release posting fails and rolls back even if the check is skipped.

## Pressure test 2: an enrollment session

`crates/orgfin-db/tests/enrollment.rs` runs one session with three invented members. Fee: PHP 650 = MF 30 + P&P 80 + SA 205 + Support to Department 200 + Misc 135. The amounts are invented. The T-shirt is PHP 350, all to the Department T-Shirt Fund.

| Member | Charge | At the table | Promissory note | Later |
|---|---|---|---|---|
| A | 650 | 650 in full; each part paid exactly | none | |
| B | 1,000 (with shirt) | 400, the 40% minimum; split 12 / 32 / 82 / 80 / 54 / 140 | 600, due in one month | pays on time; each part gets its exact remainder: 18 / 48 / 123 / 120 / 81 / 210 |
| C | 650 | 300; split 13.85 / 36.92 / 94.62 / 92.31 / 62.30 | 350 | pays late; all 350 goes to the Overdue Promissory Payment Fund |

Every payment goes through `postings::record_collection`; the test compares the lines the crate wrote against an independent copy of the pro rata rule in `tests/common`. Checks that pass: cash on hand after the session equals the sum of collections (1,350.00); B's and C's promised money sits in no fund until paid; a note before the 40% minimum is refused; the note amount is the balance and its due date defaults to one month; a second open fee note for C is refused; overpaying an enrollment or paying a note twice is refused; after all payments every enrollment shows charged = paid and the books difference is zero. Other tests in the same file cover a receipt that pays a fee and a fine together, IGP income, reversing a collection, the promissory cap, and a balance paid after the semester closed.

## What the pressure tests changed

- **The 10% promissory cap can't use the live headcount.** At the enrollment table, members are counted as they pay, so early in the session 10% of the headcount is zero or one. The schema stores `semester.expected_members`; the cap is `floor(expected_members × 10%)`, which gives 36 for 360. Where that number comes from is settled below.
- **Completing a note pays exact remainders, not a second pro rata.** Splitting B's 600 pro rata again would leave some parts a centavo off the schedule after rounding. Paying "part amount minus paid so far" lands every part exactly on its schedule amount. `enrollment_part_paid` gives those remainders.
- **A late note payment settles the member but not the parts.** C owes nothing, but C's fee parts show 350 short because that money went to the Overdue fund, as the policy says. Settlement is read from `enrollment_balance` (charged vs paid); fund reports read the journal. Per-part "collected vs expected" reports have to show the Overdue fund as its own line.
- **Leftover allocation needed a home.** After liquidation, the 591.80 returned to the funds still counted as allocated to the project, which would have understated unallocated balances forever. That's why `closeout` exists.
- **The next semester must exist before the current one closes.** The closing entry moves leftovers into the next semester's Funds from the Previous Semester, so semesters have a `planned` status. The order is: create the next semester as planned with its funds, post the closing entry, close the old semester, open the new one. A partial unique index allows only one open semester.

## Calls I made that you may want to overrule

- **One open note per member per kind.** A member can hold one fee note and one fines note at the same time, since they are separate forms. Enforced by the unique index `promissory_one_open` and the trigger `promissory_settle_first`. Imported notes may be more than one, as the paper has them, but a new note waits until all of that kind are paid. If the rule should be one open note of any kind, the index drops `kind`.
- **Imported notes route by component.** Spreadsheet notes have no fee-part detail. A late payment goes to the Overdue fund as usual. An on-time payment splits by the sheet's own columns: the fee portion to Funds from the Previous Semester, the shirt portion to the T-Shirt Fund, the fines portion to the Fines Fund.
- **An on-time payment on a note from a closed semester** (possible with a custom scholarship due date) goes to the current semester's fund made from the same fund template.
- **The fee schedule locks** once any enrollment uses it, so payments already split never shift. Enforced by triggers.
- **Duplicate or skipped booklet receipt numbers are flagged, not refused.** Real booklets do repeat, and a refusal at the enrollment table would stop the queue.
- **Tracks typed before 0.3.0 stay in `track`** as text until the treasurer matches them to the course list. A text that equals a listed track is matched when the list is saved.
- **Removing a member's details keeps the row.** `member.anonymized_at` is set and the names are blanked, so every amount still has an owner. The stored text and PDF of their notes, clearances and statements are blanked too (`document.redacted_at`), which is the only change an issued document allows besides voiding. Refused while the member owes anything, is enrolled in the open semester, or is within the retention period.
- **Member student ID is nullable** because the spreadsheet import has none. The app asks for it at the member's next enrollment.

## Settled after review

- **Expenses without a project proposal** (Philip, 2026-12-21), such as bulk-buying receipt booklets, still need a budget-release resolution. The resolution's sponsor is the payee and proponent, stored on `resolution.sponsor_name` and `sponsor_position`. The project row carries only a name, and the DV cites the resolution alone.

- **Promissory cap base** (Philip, 2026-12-21): the treasurer enters `semester.expected_members` when setting up the fee schedule, prefilled with last semester's actual headcount. The cap is 10% of that, and the session screen shows the live count beside it.

- **DV released by mistake** (Philip, 2026-12-21): cancel and replace, as described under Corrections. Dates are never cleared.
