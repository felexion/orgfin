---
title: "How fund accounting works"
description: "The ideas behind OrgFin: funds and places, budgets, how membership fees are split among funds, and why a mistake stays in the records."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# How OrgFin keeps the books

This page explains the ideas behind the screens. For steps, see the [user manual](/manual/).

## Funds and places

Every peso in OrgFin has two labels.

- The **fund** says what the money is for, such as the Student Activities Fund.
- The **place** says where the money is: a bank account, Cash on Hand or Petty Cash.

The total of all funds always equals the total of all places. OrgFin checks this when it opens and before every backup.

| What happens | Funds | Places |
| --- | --- | --- |
| Income is received | go up | go up |
| Cash is released for an expense | go down | go down |
| The bank adds interest, or takes tax or a charge | goes up or down | the bank goes up or down |
| A deposit or a withdrawal | no change | one goes down, another goes up |
| A budget is set for a project | cash doesn't change | no change |

Balances are on a cash basis. A promised payment is not money yet, so it is in no fund.

## The funds

The setup wizard offers the funds JITS uses. An organization can leave some out and add its own.

- Funds from the Previous Administration (restricted)
- Funds from the Previous Semester
- Membership Fee Fund
- Student Activities Fund
- Programs and Projects Fund
- Support to Department Fund
- Miscellaneous and Contingency Fund
- Fines Fund
- Income Fund
- Department T-Shirt Fund
- Overdue Promissory Payment Fund

The Overdue Promissory fund receives [promissory notes](/manual/notes) that are paid after the promised date.

A **restricted** fund can be budgeted or spent only when a resolution is marked as authorizing its use. Fees can't be collected into one.

## Budgets are not cash

A budget sets aside part of a fund for a project, by the adopted development plan or by a resolution. No money moves. The **Funds** screen shows three figures for each fund:

- **Cash**: what the fund holds.
- **Budgeted, not yet spent**: what is set aside for projects.
- **Free to budget**: the first minus the second.

The [development plan](/manual/projects) sets many budgets at once. It releases nothing: each project still needs its own resolution before its DV.

If the plan or a resolution budgets more than a fund holds, OrgFin warns and lets you go on, because the body has already decided. The strict check comes later: a Disbursement Voucher can't be issued when a fund it charges is short.

## From resolution to released cash

An expense goes through six stages.

1. **Proposed**: the budget lines are typed.
2. **Approved**: a resolution releases the budget. One resolution has one Disbursement Voucher (DV).
3. **DV issued**: the DV gets its number and is locked.
4. **Signed**: the Treasurer, President and Adviser have signed the paper.
5. **Cash ready**: the amount moved from the bank to Cash on Hand. This is skipped when the cash is already on hand.
6. **Released**: the payee has the cash. Only now do the funds go down.

Two kinds of expense come after the spending. A **reimbursement** pays back receipts that someone already paid. An **additional payment** pays what the receipts of a release came to above it, with a new resolution and a second DV. Both go through the same stages and checks, and both end with a Reimbursement Expense Receipt.

**Petty cash** has its own budget, set by one resolution. The whole budget is kept in the Petty Cash box, so a voucher needs no fund check of its own beyond what is left there.

Contingency is a percentage of the budget lines, 10% unless you change it.

## How fees are split

The fee schedule says how much of each fee goes to each fund. A full payment gives every fund exactly its part. A partial payment is split in the same proportion, to the centavo, and the last payment gives each fund exactly what is left.

For example, with a ₱650.00 fee of which ₱25.00 goes to the Membership Fee Fund, a payment of ₱325.00 puts ₱12.50 there.

The first payment must be at least 40% of what the member is charged. The fees stay fixed once a member has paid.

## Statements come from the journal

The Statement of Cash Flows and the Fund Movement Report are added up from the same entries as the balances, for any days. Nothing in them is typed. The first groups the entries by where the money came from and which project it paid. The second groups them by fund. Their ending totals are always equal.

The Treasurer's Report for a meeting uses the same totals, and adds the budgets, open expenses and unpaid notes.

A cash count or passbook check is kept beside the books and never changes them. The statement uses one only if nothing was recorded in that place afterwards, so an old count can't stand for new money.

## Mistakes stay visible

Nothing in the journal is edited or deleted. Undoing an entry adds a second one with the opposite amounts, a reason and who recorded it. Correcting a receipt does the same and then records it as it should have been. A cancelled DV keeps its number and is marked void.

## Document numbers

DVs are numbered automatically, for example `ORGFIN-SCS-DV-AY2627-001`. The parts are the organization's short code, the academic year and a number that restarts every academic year. [Settings](/manual/settings#paper-letterhead-and-document-numbers) can change the pattern. A number is never used twice.

## Going deeper

The [system diagrams](/documentation/diagrams/) show who uses OrgFin, how data moves through it, the steps of each task and how the records are connected.

The [database schema](/schema) describes the tables, the rules the database enforces and the tests behind them.
