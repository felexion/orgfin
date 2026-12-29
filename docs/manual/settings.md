---
title: "How to change officers, courses, logo and document numbers"
description: "Change the organization's name, courses, logo, officers, paper size, letterhead, document numbers and privacy notice in the OrgFin settings."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Change the settings

Changes affect only the documents you issue from then on. A document that was already issued stays as it was.

## Organization

Change the name, the short code, the department, the university, the contact line, the contingency, and the number of days before receipts and liquidation are due.

## Courses

List the courses of your members. Fees are the same for all of them.

- **Add a course** and **Add a track** make new ones. A track belongs to one course.
- The arrows change the order in which they are listed.
- **Retire** hides a course or track from new members. Those who have it keep it, and **Bring back** undoes it. One that nobody has can be removed.
- A new name shows everywhere, except on papers already issued.

![The Courses tab](/screens/settings-courses.png)

If you typed tracks by hand in an older version, the ones that match the list are matched when you save. The rest are listed under **Tracks typed by hand**. Choose what each one means and click **Match**.

To give a course to many members at once, see [Members](/manual/members#set-the-course-of-many-members).

## Appearance

Add the organization's logo as a PNG, JPEG or WebP of up to 5 MB, choose the accent color, and choose Light, Dark or Same as Windows. These apply at once.

![The Appearance tab](/screens/settings-appearance.png)

## Officers

Update the names when the officers change. The Treasurer, the President and the Adviser are printed on the DV. The Auditor, the President and the Adviser are printed on the liquidation report.

## Paper, letterhead and document numbers

Choose the paper size: A4, Letter, Long (8.5 x 13 inches) or half page. Set the margins and add letterhead images.

Every numbered document follows one pattern:

| Part | Becomes |
| --- | --- |
| `{org}` | The short code, such as `SCS` |
| `{doc}` | The kind of document: `DV`, `LR` for a liquidation report, `CRR` for a cash return receipt, `ML` for a member list, `MD` for a copy of a member's data, `MPN` for the privacy notice |
| `{ay}` | The school year in four digits, such as `2627` |
| `{yyyy}` | The calendar year |
| `{seq:3}` | The next number with 3 digits, such as `002` |

Each kind of document keeps its own count, so there can be a DV `001` and a liquidation report `001`.

The pattern must have the kind of document and the number. It must also have the year if the numbering restarts each year: `{ay}` for a school year or `{yyyy}` for a calendar year.

Every printed page also says **Generated with OrgFin** in small letters at the bottom.

## Funds and places

Add funds, places and income categories. This version cannot rename or remove funds and categories.

![Where money is kept, with an old bank account closed](/screens/settings-places.png)

Click **Rename** beside a place to change its name, its bank or the last 4 digits of its number. The new name shows everywhere, also in reports for past dates. Papers already issued keep the old one.

### Move to another bank

Do this when the organization changes banks, even in the middle of a semester. Don't rename the old account into the new one, or the entries of both banks will be mixed.

1. Click **Add a place** and add the new bank account.
2. On the **Cash and passbook** page, [record the last interest, tax and charges](/manual/counts#record-bank-interest-tax-and-charges) of the old account, then [check its passbook](/manual/counts#check-the-passbook).
3. On the **Income and deposits** page, click **Deposit or withdraw**. Move the whole balance from the old account to the new one, with the date and the slip number.
4. Back here, click **Close account** beside the old account.

The move changes no fund, and counts as neither income nor spending. If you carried the money as cash for a few days, record it as two moves: the old account to Cash on Hand, then Cash on Hand to the new account.

An account can be closed only when the books show nothing left in it. A closed account is no longer offered, and nothing can be recorded in it. Its old entries stay in the books and in the statements for those dates.

To undo an old entry of a closed account, or to use it again, click **Reopen** first.

## Print the privacy notice

![The Privacy tab](/screens/settings-privacy.png)

1. Type who members can ask about their data, and how to reach them.
2. Set how many years you keep the details of a former member. Agree on it with your adviser.
3. Save, then click **Print the notice**. It is one page for the members, with your contact and years on it.

The [checklist for the organization](/legal/organization) says what else the Data Privacy Act asks of you.

### Remove old details

Members appear under **Details that can be removed** when the years have passed since their last record and they owe nothing. You can also open one with **Data** on the Members page.

1. Click **Remove** and read what stays.
2. Type `REMOVE` and confirm.

The name, the student ID and the explanations on notes are taken out, with the stored PDFs of the member's notes, clearances and statements. The amounts, dates and receipt numbers stay. OrgFin records who removed them and when.

::: danger This can't be undone
Backups made before the removal still have the details, and restoring one brings them back. Delete the old backups you no longer need.
:::

## Change the username or password

Change your username or password.
