<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Promissory notes and clearance

A promissory note is a student's signed promise to pay later. The **Promissory notes** page writes them, lists who has not paid yet, and takes the payments. The **Clearance** page shows who owes nothing.

![The list of unpaid promissory notes](/screens/notes.png)

## Who can have a note

| | Note for fees | Note for fines |
| --- | --- | --- |
| Covers | The rest of the fees, after a first payment of at least 40% | The fines you choose, each one in full |
| Limit | 10% of the members you expect this semester | None |
| Form number | `PN` | `PNF` |

A student may have one unpaid note for fees and one for fines. A new one has to wait until the old one is paid.

OrgFin needs to know how many members you expect before the first note for fees. It asks on the form, or click **Set the limit** on the page.

## Write a note

1. Click **Write a note** and choose the student. During an enrollment session, the same button appears after a partial payment. For fines, it is also in the window for collecting them.
2. If the student owes both, choose **Fees** or **Fines**.
3. Check the date of signing and the promised date, which is one month later unless you change it.
4. Choose the reason, and type the student's explanation. Tick the box if you checked the supporting documents.
5. Enter who approved it, then click **Write the note**.
6. Open it to print. The page has one copy for the organization and one for the student. Have both signed.

![Writing a promissory note](/screens/note-write.png)

No money moves when a note is written.

## Take the payment

Click **Collect** beside the note. A note is paid in full, once.

![Taking the payment of an overdue note](/screens/note-pay.png)

Before you record it, the window shows which fund the money goes to:

- **On or before the promised date**, it goes to the funds of the fees, or to the Fines Fund.
- **After the promised date**, all of it goes to the Overdue Promissory Payment Fund. Nothing extra is charged.

If an enrollment session is running, choose whether the cash goes in its box. It is then part of that session's cash count.

## Follow up

The list starts with the note that was promised first, so overdue notes are on top, unless you [sort it](/manual/#sort-a-list) another way. **Print the list** saves the unpaid notes as a PDF or an Excel file.

## Import old notes

Unpaid notes from before OrgFin can come from your Excel sheet.

1. Click **Import old notes** and choose the file.
2. Check the tab and which column holds what. OrgFin guesses from the headings. If a column has the year and course together, new members get both.
3. Choose the member for each unpaid note, or click **Add them all as new members**. Look at the names first, so nobody is added twice under another spelling.
4. Click **Import**.

Rows that are already paid are left out. Importing the same sheet again skips the notes OrgFin already has. An old note that is paid on time is split by the sheet's columns for the fee, the shirt and the fines.

## Fix a mistake

- **A note that should not exist:** click **Collect** beside it, choose **Void the note** and enter the reason. The student owes the fees or fines again, and you can write a new note.
- **A wrong payment:** open the **Receipts** tab and click **Undo**. The note is unpaid again.
- **A wrong first payment:** void the note before you correct the amount, since the note was worked out from it.

## Clear a member

The **Clearance** page lists every member with everything they still owe: fees, fines and notes, old ones included.

![The Clearance page](/screens/clearance.png)

- **Clearance** makes a numbered Financial Clearance for a member who owes nothing. The Treasurer signs it.
- **Statement** makes a Statement of Account that lists what the member still owes.
- **Collect** takes a fee balance that was left in a [closed semester](/manual/semesters). It appears only beside those members.
- **Print all balances** saves the list of everyone who owes, for the President.

A member who has not enrolled this semester owes no fee for it. The page says so beside their name, so you can decide.

::: warning Names beside debts
These lists are personal information. Give them only to the officers who collect, and delete the copies you no longer need.
:::
