---
title: "How to make a Disbursement Voucher (DV)"
description: "Make a Disbursement Voucher in OrgFin: prepare the expense, issue and print the DV, record the signatures and the withdrawal, and release the cash."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Make a Disbursement Voucher (DV)

A Disbursement Voucher (DV) is the numbered paper that is signed before money is released. OrgFin makes it from an expense, which goes through steps from a draft to the release of the cash. The page of each expense shows the step it is on and what to do next.

![The list of expenses](/screens/expenses.png)

## Prepare the expense

You need a [project](/manual/projects) first.

1. Click **New expense** and keep **Release cash to be spent**. If someone already paid, see [reimburse someone who already paid](/manual/reimburse).
2. Choose the project and the resolution, and enter the payee and the purpose. If others proposed the activity too, list them under **Other proponents**. They are named on the liquidation report, and the payee signs it.
3. Add the budget lines. Tick the contingency box to add your usual percentage.
4. Divide the total among the funds.
5. Save.

![The form for a new expense](/screens/expense-form.png)

## Why OrgFin will not issue the DV

![An expense that is ready for its DV](/screens/expense-ready.png)

OrgFin will not issue the DV while any of these is true:

- there is no resolution
- the total is zero
- the fund shares do not equal the total
- the name of a signing officer is missing
- a fund does not have enough money
- a restricted fund is used without a resolution that authorizes it

It also warns you, without stopping you, when the project has other DVs, when the expense is over the project's budget, or when a quantity times its cost does not match the line's amount.

## Issue the Disbursement Voucher

1. Click **Issue the DV**.
2. Set the DV date. It cannot be earlier than the resolution.
3. If a deputy signs for an officer, tick **Someone signs in place of an officer** and enter the name.
4. Click **Preview a draft** to check the paper.
5. Click **Issue the DV**.

![The window for issuing a DV](/screens/dv-issue.png)

The DV gets the next number and its amount is locked. After this, a mistake is fixed by cancelling the DV and issuing a new one.

## Print and sign the DV

Click **Open the DV to print**, or **Save the DV as a file**. Print it and have it signed by hand. When everyone has signed, click **Record the signatures**.

![A printed Disbursement Voucher with invented details](/screens/print-dv.png)

## Record the withdrawal

If the money is in the bank, withdraw it, then click **Record the withdrawal** and enter the slip number. If you already have the cash, use **Release from Cash on Hand**.

## Release the cash

Give the cash to the payee, then click **Record the release**.

The expense then appears on the [Liquidation Reports](/manual/liquidation) page, with the date its receipts are due.

## Cancel an expense or a DV

Click **Cancel this expense**, or **Cancel this DV** once a DV is issued, and enter the reason, the date and who recorded it. If a DV was issued, its number stays in the records as void and is never used again. **Make a copy I can correct** starts a new draft with the same details.

- If the cash was already withdrawn, it stays in Cash on Hand. [Deposit it](/manual/income#record-a-bank-deposit-or-withdrawal) if you will not use it.
- If the cash was already released, cancel only when all of it has been given back.
- Once the receipts are marked complete, [open the receipts again](/manual/liquidation#correct-a-liquidation-report) first. A reimbursement can be cancelled until its report is issued.
- If a Reimbursement Expense Receipt was made, it becomes void too.

## Find a DV

The **Disbursement Vouchers** page lists every DV, void ones included. Search by number, payee, project, resolution, date or amount, or choose a status:

- **To sign:** issued, and waiting for signatures
- **To release:** signed, and the cash is not yet given
- **Released:** the payee has the cash
- **Void:** cancelled, with the reason

![The Disbursement Vouchers page](/screens/vouchers.png)

**Open** and **Save** give you the paper again. **Issue a DV** starts from an approved expense, with the same checks as above.
