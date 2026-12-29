<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Fix a problem

## Windows says it protected your PC

The installer is not signed yet. See [Installation](/installation/) before you continue.

## I forgot my password

Click **I forgot the password** on the sign-in page and type the backup passphrase. This works only if the passphrase was set on this computer.

If it was never set, close OrgFin and delete the file `login.json` from the [OrgFin folder](/documentation/data). OrgFin then asks you to create a new sign-in. The books are not affected.

## I forgot the backup passphrase

Ask the Adviser for the sealed recovery sheet. If you can still open the books, you can also click **Print the recovery sheet again** on the Backup page.

If the passphrase is lost and you can no longer open the books, the backups cannot be opened.

## I recorded something wrong

| What is wrong | What to do |
| --- | --- |
| Income, a deposit or a withdrawal | [Undo it](/manual/income#undo-an-entry) and record it again |
| An enrollment payment | [Correct or undo it](/manual/enrollment#fix-a-payment) |
| Attendance or a fine | [Fix it on Events and fines](/manual/fines#fix-a-mistake) |
| A budget | [Undo it](/manual/budgets#fix-a-budget) |
| An adopted development plan | [Reopen it](/manual/projects#change-an-adopted-plan) |
| A DV that was issued | [Cancel it](/manual/expenses#cancel-an-expense) and make a corrected copy |
| Receipts or a liquidation report | [Open the receipts again](/manual/liquidation#fix-a-mistake) |
| Bank interest, tax or a charge | [Undo it](/manual/income#undo-an-entry) and record it again |
| A cash count or passbook check | [Remove it](/manual/counts#fix-a-mistake) and check again |
| A petty cash voucher | [Void it](/manual/petty#attach-the-receipts) and issue a correct one |
| The name of a bank account or another place | [Rename it](/manual/settings#funds-and-places) |
| Opening balances | [Undo them](/manual/setup#enter-the-opening-balances) before recording anything else |

## Everything is locked and the buttons are gone

You are looking at a closed semester. Click **Back to the current semester** at the top of the page. See [closed semesters](/manual/semesters#look-at-a-closed-semester).

## The cash or the passbook does not match the books

Look for a receipt, deposit, withdrawal or release that is not recorded, and for interest, tax or a charge that only the passbook shows. See [Cash and passbook](/manual/counts).

## I can't issue a DV

The expense page lists what is missing. See [the list of reasons](/manual/expenses#check-it).

## The books will not open

OrgFin shows a page where you can restore a backup, and tells you the folder it uses. Files that would not open are kept in the backups folder. Do not delete anything there until the books are working again.

## Checking for updates does not work

The computer may be offline, or GitHub may be blocked on that network. Nothing else in OrgFin needs the internet, so you can keep working and try again later.

## The update was not installed

Your books and the version you have are not changed. The message says why:

- **An enrollment session has not ended.** End it, then try again.
- **The update was not signed by OrgFin's makers.** Don't install that file by hand either. Report it.
- **It could not be downloaded.** Try again on another network, or [install it by hand](/installation/update#install-it-by-hand).

## Report a problem

Open an [issue on GitHub](https://github.com/felexion/orgfin/issues). Say what you did, what you expected and what happened.

::: danger
Issues are public. Never attach a backup, the books, a member list, or a picture that shows real names, student IDs or balances.
:::
