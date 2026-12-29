---
title: "Error messages and how to fix them"
description: "What each OrgFin error message means and what to do: the DV is short, a receipt is already recorded, the backup didn't open, and more."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Error messages

These are messages that OrgFin shows, with what to do about each one. Names, amounts and dates in them are replaced by "…". If OrgFin refuses something, it has not saved it.

For problems without a message, see [Fix a problem](/manual/problems).

## Disbursement Vouchers and expenses

### No resolution has released this budget yet

The expense has no resolution, so the DV can't be issued. [Add the resolution](/manual/budgets#add-a-resolution), then edit the expense and choose it.

### … holds …, short by …

The fund doesn't have enough money for its share. Edit the expense and move part of the share to another fund, or record the income that is not in the books yet. A DV can't be issued on money that the fund doesn't have.

### The fund shares add up to …, but the DV total is …

The amounts you divided among the funds don't equal the total of the expense. Edit the expense and correct the shares.

### The … signs the DV, but no name is set in Settings

The Treasurer, the President and the Adviser are printed on every DV. Enter the missing name under [Officers](/manual/settings#officers).

### … is restricted, and the resolution is not marked as authorizing its use

A restricted fund can be spent only when a resolution allows it. If the resolution really does, edit it and choose the fund under **Restricted funds it authorizes using**. If it is already locked, or doesn't allow the fund, you need another resolution or another fund.

### This resolution already releases the budget for …. One resolution has one DV

Another expense already uses that resolution. Choose a different one, or [cancel the other expense](/manual/expenses#cancel-an-expense-or-a-dv) if it was a mistake.

### The DV is issued, so this expense is locked. Cancel it and redo it instead

An issued DV can't be edited. [Cancel it](/manual/expenses#cancel-an-expense-or-a-dv), then use **Make a copy I can correct**.

### The DV must be signed before release

Click **Record the signatures** on the expense page once everyone has signed the paper. Then record the release.

### Cash on Hand is short by …

The books say there is less cash than you want to take out. Usually a withdrawal from the bank is not recorded yet. [Record it](/manual/income#record-a-bank-deposit-or-withdrawal), or for an approved expense use [Record the withdrawal](/manual/expenses#record-the-withdrawal). The same message can name a bank account or Petty Cash.

## Liquidation

### The receipts are … more than the … released

The payee spent more than they were given. See [spending above the release](/manual/liquidation#pay-for-spending-above-the-release).

### This expense is being liquidated. Open its receipts again first

The receipts were already marked complete. On the **Liquidation Reports** page, open the expense and click [Open the receipts again](/manual/liquidation#correct-a-liquidation-report).

## Enrollment and receipts

### Receipt … is already recorded this semester

Check the number in the booklet. If you typed it right, [search](/manual/#finding-things) for it to see who has it, then [correct that payment](/manual/enrollment#correct-or-undo-a-payment).

### The session … has not ended yet. End it before starting a new one

Only one enrollment session can be open. [End the open one](/manual/enrollment#pause-or-end-the-enrollment-session) first.

### Members are already charged by this fee schedule, so it can't change this semester

The fees are fixed once a member pays. New fees can start with the [next semester](/manual/semesters).

### … signed a promissory note for the … left

The rest of this student's fees is on a note. [Record the payment on the note](/manual/notes#record-the-payment-of-a-promissory-note), not in Enrollment.

## Promissory notes

### … has paid …. A promissory note needs at least …

A note for fees needs a first payment of at least 40% of the total. [Record a payment](/manual/enrollment#record-a-membership-payment) for the rest of that part first.

### All … promissory notes allowed this semester are used

Notes for fees are limited to 10% of the members you expect. If you expect more members now, click **Change the limit** on the **Promissory notes** page. Otherwise the student has to pay in full.

### … still has an unpaid promissory note for …. That one has to be paid first

A student can have one unpaid note for fees and one for fines. Collect the old note before you write another of the same kind.

## Excel files

### This file can't be read as a spreadsheet

Open the file in Excel or another spreadsheet program, save it as an **Excel workbook (.xlsx)**, and import that copy.

### No IN and OUT columns were found

The fines sheet needs a row with IN and OUT, and each event's name above them. See [Import a fines sheet from Excel](/manual/fines#import-a-fines-sheet-from-excel).

### No list of promissory notes was found

The sheet needs a row of titles, such as Name, Unpaid Balance and Promised Date. See [Import old promissory notes from Excel](/manual/notes#import-old-promissory-notes-from-excel).

## Bank accounts

### … is closed. Reopen it in Settings first

You tried to record or undo something in a bank account that was closed. If it really belongs there, reopen the account under [Funds and places](/manual/settings#funds-and-places), record it, and close the account again. If not, choose another account.

### … still holds …. Move it to another place first

A bank account can be closed only when the books show nothing left in it. See [Move to another bank](/manual/settings#move-to-another-bank).

## Sign-in and backups

### The username or password is wrong

Check Caps Lock and try again. If you forgot it, see [I forgot my password](/manual/problems#i-forgot-my-password).

### No backup passphrase is set on this computer

The passphrase can reset a forgotten password only on the computer where it was set. See [I forgot my password](/manual/problems#i-forgot-my-password) for the other way.

### The backup didn't open. Check the passphrase

Type the passphrase as it is on the recovery sheet. Capital letters, digits and dashes count. A backup opens only with the passphrase that was set when it was made, so an old file may need the old sheet.

### The backup file is damaged or incomplete

The file was not copied completely, or was changed. Copy it again from the USB drive or the folder it came from, or use another backup.

### The books and attached files are over 2 GB

A backup can hold no more than that, so none was made. [Report it](/manual/problems#report-a-problem). Don't delete files from OrgFin's folder yourself.

### This backup was made by a newer OrgFin

[Update OrgFin](/installation/update) on this computer, then restore.

### OrgFin could not open the books

Close OrgFin and open it again. If the message comes back, [restore your latest backup](/manual/backup#restore-from-a-backup). Don't delete anything in the folder that the page shows.

## Closed semesters

### A closed semester can be read and printed, but not changed

Click **Back to the current semester** at the top of the page, and record it there. See [closed semesters](/manual/semesters#look-at-a-closed-semester).

## Updates

### GitHub could not be reached. Check the internet connection and try again

The computer is offline, or the network blocks GitHub. OrgFin works without it, so you can try again later on another network.

### An enrollment session has not ended. End it first, then update

[End the session](/manual/enrollment#pause-or-end-the-enrollment-session), then install the update.

### This copy of OrgFin can't update itself. Use the download page

[Install the new version by hand](/installation/update#install-it-by-hand). Your books stay where they are.

### The update was not signed by OrgFin's makers, so it was not installed

Don't install that file by hand either. [Report it](/manual/problems#report-a-problem).

### This version could not update the books, so they were put back as they were

Nothing is lost. Install the version you had before, and [report the message](/manual/problems#report-a-problem) without any names or amounts.
