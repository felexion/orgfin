<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# OrgFin database schema

The schema lives in `crates/orgfin-db/migrations/` as ordered SQL scripts. The `orgfin-db` crate embeds them, runs them on open, and refuses a database whose `user_version` is newer than it knows. A script that has shipped in a tagged release is never edited; changes go in a new script.

| Script | Contents |
|---|---|
| `0001_core.sql` | org, academic years, semesters, officers, fund templates, funds, locations, documents and numbering, page setup, resolutions, development plan, projects, allocations, expenses, the journal, petty cash vouchers, expense receipts, audit log, balance views |
| `0002_collections.sql` | promissory note policy per semester, members, income categories, fee schedule, enrollment sessions and ledger, fines, promissory notes, booklet receipts, payments, enrollment views |

## The model in five rules

1. **Money is whole centavos** in INTEGER columns. PHP 12,563.10 is `1256310`.
2. **Every peso has a fund and a location.** A journal line carries a fund, a location, or both. Income and disbursements carry both. Deposits and withdrawals carry only locations, so fund balances don't move. Fund transfers carry only funds, so location balances don't move.
3. **Every entry balances**: the sum of its fund lines equals the sum of its location lines. So the total of all funds always equals the total of all locations, and `ledger::books_difference` must return zero.
4. **Balances are sums, never stored.** `fund_balance`, `location_balance`, `project_fund_remaining` and `fund_allocation` are views.
5. **History is append-only.** Triggers refuse UPDATE and DELETE on the journal, payments, allocations and the audit log. An issued document can only be voided (keeping its number) or get its PDF attached once. A closed semester refuses new entries.

## Who checks what

SQLite constraints and triggers catch anything that one row can get wrong: bad dates, zero amounts, a line with neither fund nor location, a disbursement with no expense, a fund transfer with no resolution, edits to history, posting into a closed semester.

`ledger::post_entry` checks what needs the whole entry, inside the caller's transaction:

- the entry balances, and each payment equals the sum of its lines;
- the semester is open and every fund belongs to it (semester close and turnover may also reach into the next semester's funds);
- money leaving a restricted fund (Funds from the Previous Administration) needs a resolution listed in `resolution_authorized_fund` for that fund;
- after the write, no touched fund and no touched location is below zero. This is the strict cash check. It runs at release even if the UI skipped `check_dv_cash` at DV time.

`ledger::check_dv_cash` runs the same fund check before a DV is issued. `ledger::allocation_shortfalls` reports where a DV exceeds what remains allocated to the project. That one only warns, as decided.

Pro rata splits, fund routing and document data are computed in TypeScript and arrive as finished lines. Rust doesn't recompute them; it refuses anything that doesn't add up.

## Allocations

Allocations are earmarks, not cash. `allocation_line` rows add (positive) or return (negative) an amount for a project in a fund. Kinds:

- `dev_plan`: the adopted development plan's project budgets.
- `allocate` / `reallocate`: by resolution (Res. 46 and Res. 45 patterns). A multi-fund allocation such as Res. 47 is one entry with one line per fund.
- `petty_cash`: the petty cash resolution (Res. 19 pattern). The cash itself moves to the Petty Cash location with a `location_transfer` entry, and each PCV is a `petty_cash_spend` against the petty cash project.
- `closeout`: written automatically when an expense closes. It returns whatever the project didn't spend to the fund's unallocated balance. It needs no resolution because no new spending is authorized.

A fund's unallocated balance is its cash minus what is still allocated to projects. It can go negative when the body allocates more than the fund holds; the app warns, and the cash check at release is what blocks.

## Pressure test 1: Resolution No. 47

`crates/orgfin-db/tests/res47.rs` replays it. Opening balances are 1st semester fee inflows for 398 members (MF 9,950.00, SA 85,570.00, P&P 29,850.00) plus PHP 100,000.00 in Funds from the Previous Administration, all in the bank.

| Step | What is written | Result |
|---|---|---|
| Res. 47 adopted | resolution; unplanned project; one `allocate` entry with three lines: MF 4,920.00, SA 3,934.70, P&P 3,708.40 | unallocated drops by each share |
| Expense | three budget lines totaling 11,421.00; contingency computed at 10% = 1,142.10; DV total 12,563.10; three `expense_fund_share` rows | DV total = shares total = resolution amount |
| DV issued | cash check passes; number `ORGFIN-JITS-DV-AY2627-001`; document snapshot lists all three fund shares | |
| Withdrawal | Bank −12,563.10, Cash on Hand +12,563.10, no fund lines | fund balances unchanged |
| Release | one entry, three lines, each fund charged its share from Cash on Hand | |
| Receipts | 11,800.00 spent | 763.10 to return |
| Cash return | pro rata to the three funds: 298.85 / 239.00 / 225.25 | net spent per fund sums to 11,800.00 |
| Close | `closeout` allocation returns 763.10 to unallocated | each fund's unallocated = its cash |

The same file also shows the DV refused when the Student Activities Fund holds only 3,000.00. `check_dv_cash` names the fund and the shortfall, and the release posting fails and rolls back even if the check is skipped.

## Pressure test 2: an enrollment session

`crates/orgfin-db/tests/enrollment.rs` runs one session with three invented members. Fee: PHP 650 = MF 25 + P&P 75 + SA 215 + Support to Department 200 + Misc 135. Only the first three parts are from the real JITS schedule; the other two are made up so the test has five parts. The T-shirt is PHP 350, all to the Department T-Shirt Fund.

| Member | Charge | At the table | Promissory note | Later |
|---|---|---|---|---|
| A | 650 | 650 in full; each part paid exactly | none | |
| B | 1,000 (with shirt) | 400, the 40% minimum; split 10 / 30 / 86 / 80 / 54 / 140 | 600, due in one month | pays on time; each part gets its exact remainder: 15 / 45 / 129 / 120 / 81 / 210 |
| C | 650 | 300; split 11.54 / 34.62 / 99.23 / 92.31 / 62.30 | 350 | pays late; all 350 goes to the Overdue Promissory Payment Fund |

Checks that pass: cash on hand after the session equals the sum of collections (1,350.00); B's and C's promised money sits in no fund until paid; a second open fee note for C is refused; a payment whose lines don't sum to it is refused; after all payments every enrollment shows charged = paid and the books difference is zero.

## What the pressure tests changed

- **The 10% promissory cap can't use the live headcount.** At the enrollment table, members are counted as they pay, so early in the session 10% of the headcount is zero or one. The schema stores `semester.expected_members`; the cap is `floor(expected_members × 10%)`, which gives 39 for 398. Where that number comes from is settled below.
- **Completing a note pays exact remainders, not a second pro rata.** Splitting B's 600 pro rata again would leave some parts a centavo off the schedule after rounding. Paying "part amount minus paid so far" lands every part exactly on its schedule amount. `enrollment_part_paid` gives those remainders.
- **A late note payment settles the member but not the parts.** C owes nothing, but C's fee parts show 350 short because that money went to the Overdue fund, as the policy says. Settlement is read from `enrollment_balance` (charged vs paid); fund reports read the journal. Per-part "collected vs expected" reports have to show the Overdue fund as its own line.
- **Leftover allocation needed a home.** After liquidation, the 763.10 returned to the funds still counted as allocated to the AWS project, which would have understated unallocated balances forever. That's why `closeout` exists.
- **The next semester must exist before the current one closes.** The closing entry moves leftovers into the next semester's Funds from the Previous Semester, so semesters have a `planned` status. The order is: create the next semester as planned with its funds, post the closing entry, close the old semester, open the new one. A partial unique index allows only one open semester.

## Calls I made that you may want to overrule

- **One open note per member per kind.** A member can hold one fee note and one fines note at the same time, since they are separate forms. Enforced by the unique index `promissory_one_open`. If the rule should be one open note of any kind, the index drops `kind`.
- **Imported notes route by component.** Spreadsheet notes have no fee-part detail. A late payment goes to the Overdue fund as usual. An on-time payment splits by the sheet's own columns: the fee portion to Funds from the Previous Semester, the shirt portion to the T-Shirt Fund, the fines portion to the Fines Fund.
- **An on-time payment on a note from a closed semester** (possible with a custom scholarship due date) goes to the current semester's fund made from the same fund template.
- **The fee schedule locks** once any enrollment uses it, so payments already split never shift.
- **Duplicate or skipped booklet receipt numbers are flagged, not refused.** Real booklets do repeat, and a refusal at the enrollment table would stop the queue.
- **Member student ID is nullable** because the spreadsheet import has none. The app asks for it at the member's next enrollment.

## Settled after review

- **Expenses without a project proposal** (Philip, 2026-12-21), such as bulk-buying receipt booklets, still need a budget-release resolution. The resolution's sponsor is the payee and proponent, stored on `resolution.sponsor_name` and `sponsor_position`. The project row carries only a name, and the DV cites the resolution alone.

- **Promissory cap base** (Philip, 2026-12-21): the treasurer enters `semester.expected_members` when setting up the fee schedule, prefilled with last semester's actual headcount. The cap is 10% of that, and the session screen shows the live count beside it.
