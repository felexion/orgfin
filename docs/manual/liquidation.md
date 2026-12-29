---
title: "How to make a liquidation report"
description: "Liquidate an expense in OrgFin: enter the receipts, make an Acknowledgement Receipt, return unspent cash, and print the liquidation report."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Make a liquidation report

Liquidation shows how the released cash was spent. The **Liquidation Reports** page lists every released expense that is not closed yet, with the overdue ones first.

![The Liquidation Reports page](/screens/liquidations.png)

Receipts are usually due 7 days after the activity, and the report after 15 days. You can change both in [Settings](/manual/settings#organization).

## Enter the receipts

Open the expense from the list. For each receipt:

1. Enter the date and the receipt number once.
2. For the first item, choose the **budget line** it was spent on and enter what was bought. The budget lines are those of the DV, with the contingency. If it was not planned, choose **Not in the budget**.
3. Enter the quantity and the unit cost if the receipt shows them. OrgFin fills in the amount.
4. Click **Add an item** for everything else on the same receipt. Its items can go to different budget lines.
5. Check the **Receipt total** against the paper, then click **Add the receipt**.

![The receipts of an expense](/screens/liquidation.png)

OrgFin points out a quantity and cost that do not match the amount, a date outside the activity, and a receipt number that is entered twice. It does not stop you, because the paper may really say so.

**Budget and spending** compares each line of the DV with what was spent on it, so you can see which ones went over.

You can attach photos or scans of the receipts at the bottom of the page.

## If the seller has no official receipt

Some sellers can't issue an official receipt, such as a tricycle driver or a market vendor. Leave the receipt number blank, add the receipt with everything the seller sold, then click **None? Make an AR** and type the seller's name.

OrgFin makes a numbered Acknowledgement Receipt (AR). Print it and have the seller sign it. Its number is used as the receipt number on the report.

A receipt with an AR can't change, except for its budget lines. To correct it, click **Void** beside the AR first.

![A printed Acknowledgement Receipt with invented details](/screens/print-ar.png)

## If someone used their own money

The payee, or another proponent, may pay for something themselves and take the money back from the released cash. Tick **Paid with someone's own money** on that receipt.

When you mark the receipts complete, enter who was **paid back**. OrgFin makes a Reimbursement Expense Receipt (RER) for that person and the Treasurer to sign, and the liquidation report shows its number and amount. The books don't change, because the cash already left with the release.

If the payee paid for everything before any cash was released, see [reimburse someone who already paid](/manual/reimburse).

## Return the unspent cash

When every receipt is in, click **The receipts are complete**. If the payee spent less than what was released, count the cash they give back and click **Receive**.

The cash goes to Cash on Hand and back to the funds it came from. OrgFin issues a Cash Return Receipt (CRR) for the payee.

## Pay for spending above the release

If the receipts add up to more than what was released, the excess needs a new resolution and its own DV.

1. Enter all the receipts, then click **Prepare the additional payment**. The amount is what the receipts are above the release.
2. Choose the new resolution, enter the purpose, and choose the funds that pay for it.
3. Issue its DV, have it signed and release the cash, with the same checks as any [expense](/manual/expenses#why-orgfin-will-not-issue-the-dv).
4. Print the Reimbursement Expense Receipt (RER) for the payee and the Treasurer to sign.
5. Go back to the first expense and click **The receipts are complete**.

![A liquidation with spending above the release](/screens/overspent.png)

There is one liquidation report. It shows both payments.

If the organization will not pay for the excess, leave it out of the receipts.

## Issue the liquidation report

1. Have the Auditor check the original receipts.
2. Click **Issue the report** and set the date.
3. If a deputy signs for an officer, tick **Someone signs in place of an officer** and enter the name.
4. Click **Open the report to print**, and have it signed by the Auditor, the payee, the President and the Adviser.

The report lists the receipts under the lines of the budget. What one receipt has under a line is one numbered entry. Each page has the name of the organization, or your [letterhead image](/manual/settings#paper-letterhead-and-document-numbers).

![A printed liquidation report with invented details](/screens/print-lr.png)

## Record the adoption of the report

After a meeting adopts the report, click **Record the adoption** and enter the date of the meeting. This closes the expense, and returns what is left of its budget to the fund.

## Correct a liquidation report

Before the report is adopted, click **Open the receipts again** and enter the reason. The report, the Cash Return Receipt and the RER for own money become void, and their numbers are not used again. The returned cash is taken out of Cash on Hand until you record it again.

For a reimbursement, click **Take the report back** instead. The receipts stay as they were paid. To correct those, [cancel the DV](/manual/expenses#cancel-an-expense-or-a-dv).

After the adoption, the expense stays closed.
