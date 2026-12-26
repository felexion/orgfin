<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Enrollment

Use the **Enrollment** page to take membership payments, and the **Members** page to see everyone on record and to print the member list.

## Set the fees first

Before the first session, the Enrollment page lists what is still missing, such as the fees or an officer's name. Each line has a button that takes you there.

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

The payment form stays on the page of the running session, and gets ready for the next student after each payment.

1. Type the student's name or ID and press **Enter**. The list shows the year level, and who is not enrolled, partly paid or paid in full.
2. If the student is not listed, choose **Add as a new student** at the end of the list. What you typed is already filled in. Complete the student ID, the name, the year level and the course. If there is only one course, it is already chosen.
3. Tick the optional items they want. The bill and its total follow.
4. Check the amount. The buttons below it fill in the full amount or the minimum.
5. If you like, enter the **Cash handed over** to see the change to give. This is not recorded.
6. Check the receipt number against the booklet, then press **Enter** or click **Save the payment**.

![The payment form in a running session](/screens/payment.png)

The payment you just saved stays below the form with its receipt number and what is still owed. **Correct** and **Undo** are beside it.

The line at the bottom says who receives the money and the date. Click **Change** when someone else takes over.

- The first payment must be at least 40% of the total. The rest can be paid later, or promised in a [promissory note](/manual/notes).
- A payment cannot be more than what the student still owes.
- The optional items cannot be changed after the first payment.
- A student with a promissory note pays the rest through the note. The form has a button for it.
- If a student comes on another year's day, OrgFin mentions it but still accepts the payment.

## Receipts

OrgFin points out receipt numbers that were skipped or repeated. If you spoiled a receipt, click **Record a spoiled receipt** while the session is running, so the number is accounted for.

## Fix a payment

- **Correct** changes a wrong amount or receipt number.
- **Undo** removes a payment that was recorded for the wrong student.

Both need a reason, and both also work after the session ends. The original stays in the records.

Receipts for fines and promissory notes are fixed on their own pages.

## Pause or end the session

The top of the page counts who paid in full and in part, what was collected, and the cash that should be in the box.

Use **Pause** for a break and **Resume** to continue.

At the end of the day, click **End session**. Skipped and repeated receipt numbers are listed first, so look for them in the booklet. Then count the cash and type how many pieces you have of each bill and coin. OrgFin adds them and compares the sum with what should be in the box. You can also type only the total.

![The window for ending a session](/screens/session-end.png)

If the amounts differ, OrgFin records the difference but does not change the balances. Look for the cause first: a wrong amount, a missing payment or a skipped receipt. An ended session cannot be opened again.

If the backup passphrase is set, OrgFin also makes an automatic backup. Afterwards, [deposit the cash](/manual/income#deposit-or-withdraw).

## Set the course of many members

If your members were added before you [listed the courses](/manual/settings#courses), set them together.

1. On the **Members** page, click **Set the course of many**.
2. Find and tick the members. The box at the top ticks everyone listed.
3. Choose the course and click the button beside it.

An enrollment that was already recorded this semester follows the new course.

## Give a member their data

A member may ask for a copy of what is recorded about them. Click **Data** beside their name, choose PDF or Excel, and choose where to save it. The file has their details, enrollments, payments, fines, notes and clearances. Check that it is really them who asks.

The same window says when their details can be [removed](/manual/settings#remove-old-details).

## Print the Summary of Collection

Open the ended session and click **Summary of Collection**. The PDF shows what was collected in fees and fines, the bills and coins you counted, and whether the cash was over or short. The collectors sign it, and the President notes it.

![The window for the Summary of Collection](/screens/summary.png)

If you correct a receipt later, make a new summary. It takes the next number, and the old one is marked void.

## Print the member list

![The Members page](/screens/members.png)

Open the **Members** page and click **Export members**. Choose an Excel file or a **PDF to sign**, and choose one session or all of them.

![The window for exporting members](/screens/export.png)

Each list you save gets its own number, such as `ORGFIN-SCS-ML-AY2627-001`.

The list shows each member's course, year and track, and counts the members of each course. It never shows peso amounts. A student who has paid only part of the fee is included as a confirmed member.

![A printed member list with invented names](/screens/print-members.png)

::: warning Student data
The list has names and student IDs. Share it only with people who need it.
:::
