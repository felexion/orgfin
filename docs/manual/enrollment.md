<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Enrollment

Use the **Enrollment** page to take membership payments and to print the member list.

## Set the fees first

Open the **Fees** tab. Enter the mandatory fee, then add optional items such as a shirt. Choose the fund that each one goes to. Restricted funds cannot be used here.

![The Fees tab](/screens/fees.png)

::: warning
The fees are fixed once a member pays. Check the amounts with the other officers first.
:::

## Start a session

A session is one day or one shift at the enrollment table.

1. Click **Start a session**.
2. Choose the day. Days 1 to 4 are for 1st to 4th years, and Day 5 is for late and irregular students.
3. Enter the date and the first receipt number of the booklet.
4. Enter the starting cash for change. This is not counted as income.
5. Enter the collectors' names, separated by commas.

Only one session can be open at a time.

![A running enrollment session](/screens/session.png)

## Record a payment

1. Click **Record a payment**.
2. Search for the student. If they are not listed, click **New member** and enter the student ID, the name and the year level.
3. Tick the optional items they want.
4. Enter the amount and check the receipt number against the booklet.
5. Click **Save and go to the next**.

![The form for recording a payment](/screens/payment.png)

- The first payment must be at least 40% of the total. The rest can be paid later.
- A payment cannot be more than what the student still owes.
- The optional items cannot be changed after the first payment.
- If a student comes on another year's day, OrgFin mentions it but still accepts the payment.

## Receipts

OrgFin points out receipt numbers that were skipped or repeated. If you spoiled a receipt, click **Record a spoiled receipt** while the session is running, so the number is accounted for.

## Fix a payment

- **Correct** changes a wrong amount or receipt number.
- **Undo** removes a payment that was recorded for the wrong student.

Both need a reason, and both also work after the session ends. The original stays in the records.

## Pause or end the session

Use **Pause** for a break and **Resume** to continue.

At the end of the day, count the cash and click **End session**. Type the amount you counted. OrgFin compares it with what should be there.

![The window for ending a session](/screens/session-end.png)

If the amounts differ, OrgFin records the difference but does not change the balances. Look for the cause first: a wrong amount, a missing payment or a skipped receipt. An ended session cannot be opened again.

If the backup passphrase is set, OrgFin also makes an automatic backup. Afterwards, [deposit the cash](/manual/income#deposit-or-withdraw).

## Print the member list

![The Members tab](/screens/members.png)

Click **Export members**. Choose an Excel file or a **PDF to sign**, and choose one session or all of them.

![The window for exporting members](/screens/export.png)

The list never shows peso amounts. A student who has paid only part of the fee is included as a confirmed member.

![A printed member list with invented names](/screens/print-members.png)

::: warning Student data
The list has names and student IDs. Share it only with people who need it.
:::
