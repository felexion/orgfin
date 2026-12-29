---
title: "How to record event attendance and collect fines"
description: "Add an event in OrgFin, record who missed the sign-in or sign-out, import a fines sheet from Excel, and collect, waive or correct a fine."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Record attendance and collect fines

The **Events and fines** page works like a fines sheet: IN and OUT under each event, one student per row, and a total. A student who missed the sign-in or the sign-out owes the event's fine for each.

![The fines sheet with four events](/screens/fines.png)

| Cell | Meaning |
| --- | --- |
| 0 | The student was present |
| 50, or the event's own fine | The student missed it |
| Blank | Nothing is recorded, so there is no fine |

A green fine is paid. A crossed out fine is waived. An orange one is on a [promissory note](/manual/notes) that is not paid yet. When there are more events than fit, use **Earlier events** and **Later events**. The total always counts every event.

## Add an event

1. Click **Add an event**.
2. Enter its name, its date and the fine for each miss. The usual fine is ₱50.
3. Save. The attendance page opens.

The fine can't change once attendance is recorded for the event.

## Record attendance at an event

Click the event's name on the sheet to open its attendance.

1. Find each student who missed the sign-in or the sign-out, and click the cell until it shows the fine.
2. Click **Fill the blanks with 0** to mark everyone else as present. If you typed something in the search box, this fills only the students it found.
3. Click **Save**.

![The attendance of one event](/screens/fines-attendance.png)

Leave a cell blank for a student who did not have to attend.

## Import a fines sheet from Excel

If you already keep a fines sheet in Excel, you don't have to type it again. The sheet needs a row with IN and OUT, and each event's name above them.

1. [Add the members](/manual/enrollment) first. OrgFin does not create members from the file.
2. Click **Import from Excel** and choose the file.
3. Check the tab and the columns that hold the student ID and the name. If the sheet has a course column, members without a course get theirs from it.
4. Enter the date of each new event. Untick an event to leave it out.
5. Look at the rows under **To check**. OrgFin matches students by ID, then by name. For a row it could not match, choose the member or leave it out.
6. Click **Import**.

![Checking a fines sheet before importing it](/screens/fines-import.png)

Nothing is recorded before the last step. You can import the same sheet again after changing it. OrgFin shows what will change, blank cells erase nothing, and fines that are already paid or waived stay as they are.

::: warning Fines that were already paid
Imported fines are all owed. If some were paid before you started using OrgFin, and that money is part of your opening balances, waive them with the old receipt number as the reason. Collecting them would count the money twice.
:::

## Collect a fine

1. Click **Collect** beside the student.
2. Untick the fines they are not paying now. Each fine is paid in full.
3. Write the booklet receipt, and enter its number and date.
4. Click **Record**.

![Collecting a student's fines](/screens/fines-collect.png)

The money goes to Cash on Hand and the Fines Fund. If an enrollment session is running, choose whether the cash goes in its box.

A student who can't pay yet can sign a note instead. Click **Write a promissory note** in the same window.

Fines left from a [closed semester](/manual/semesters) are on the **Earlier semesters** tab.

## Waive a fine

Click **Collect** beside the student, choose **Waive**, and enter the reason. The student no longer owes the chosen fines. **Take back the waiver** makes them owed again.

## Correct a wrong fine or attendance

- **Wrong attendance:** open the event and change the cell.
- **Wrong receipt:** open the **Receipts** tab, click **Undo**, and collect again. Both entries stay in the books.
- **An event that should not be there:** open it and click **Delete the event**. An event with a collected fine can't be deleted.

A fine that is paid, waived or on a promissory note can't change on the sheet. Undo the receipt, take back the waiver or void the note first.
