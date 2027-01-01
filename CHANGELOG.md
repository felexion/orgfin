<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Changelog

What changed in each published version of OrgFin. The section of a version is also its release notes on GitHub.

## [0.3.1-beta.1]

Fixes for the first beta. Nothing new is added, and the books don't change, so books made with 0.3.0-beta.1 open as they are. Books made with older versions are backed up first, then updated.

### Fixed

- **Papers about an earlier school year name that year's officers.** Before, a statement or a member list printed for a closed semester named the officers of the current year.
- **A bank entry that was undone no longer counts as money received and spent** in the Fund Movement Report. The balances were right, and so was the Statement of Cash Flows.
- **The Cash Return Receipt and the liquidation report match the books to the centavo** when cash goes back to several funds. Before, the odd centavo could be printed beside another fund than the one that got it. Papers already issued stay as they are.
- **Budgets, petty cash and the development plan accept only a resolution of the current school year**, as transfers between funds already did.
- A very small amount that is split over several funds can't give one of them less than zero, or more than it is owed.
- Without internet, OrgFin looks for a new version once after you sign in. Before, it tried again each time you saved something, and you waited for it.
- A paper that is replaced or taken back is never marked void on a day before its own date.
- When you cancel a reimbursement and redo it, its receipts keep their budget line and the **own money** tick.
- OrgFin says plainly that a former member can't be edited after their details were removed.
- The [page on personal information](https://felexion.github.io/orgfin/documentation/data#removing-old-details) said that approvals on notes are removed with a former member's details. The name of the officer who approved a note stays, and the page now says so.

### Security

- The end of a semester can't be reversed by any part of OrgFin. Before, only the screens refused it.
- The window of the app refuses embedded objects, forms that send data elsewhere, and a changed base address.

### Limits

- The limits of 0.3.0-beta.1 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-beta.1]

The first beta. It has every feature planned for 1.0.0, and only fixes will be added until then. Books made with earlier versions open in it. OrgFin makes a backup first, then updates them. They can't be opened with an earlier version afterwards.

### New

- **Receipts with many items.** Enter the date and number of a receipt once, then everything on it. Each item goes to a line of the budget, and OrgFin compares what was planned with what was spent.
- **Paid with own money.** A receipt that someone paid themselves and took back from the released cash gets a Reimbursement Expense Receipt, and shows on the liquidation report.
- **More than one proponent.** List the others on the expense, and the liquidation report names them.
- **Move money between funds** by resolution, on the **Resolutions** and **Funds** pages. Enter what each fund gives and gets. The cash stays where it is.
- **OrgFin tells you when a new version is out.** It looks after you sign in and shows what changed. One click backs up the books, installs it and opens OrgFin again. It never installs anything without asking, and says nothing during an enrollment session. You can turn this off on the **Help** page.
- **A reminder to save a backup.** The Overview shows it when there are new entries and you have not saved a backup yourself for 14 days.

### Changed

- **The liquidation report has a new layout**: cash inflows, cash outflows under the lines of the budget, reimbursements and returns with their numbers, a certification, and a date beside each signature. Reports already issued keep the old one.
- One Acknowledgement Receipt covers everything on a receipt.
- OrgFin now connects to GitHub after you sign in, to ask for the newest version. Before, it did so only when you clicked **Check for updates**. It still sends nothing about you or your organization. The Privacy Notice says so.
- **There are no more Linux versions.** Windows and macOS stay.

### Fixed

- If the computer stops in the middle of restoring a backup, the books come back the next time OrgFin opens. Before, OrgFin opened empty, with the old books left in its folder.
- A backup that would be too large to restore is no longer made, and the Overview warns you long before that.
- An Excel file that is small but unpacks to far too much is refused. Before, it could freeze the computer.

### Limits

- Versions before 0.3.0-alpha.7 can't update themselves. Install this one by hand.
- The macOS version is best effort. It is started on GitHub's machines, but nobody has used it for real work. macOS warns that Apple has not checked the app.
- Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.8]

The eighth test version, for organizations that change banks. The books themselves don't change, so books made with 0.3.0-alpha.7 open as they are. Books made with older versions are backed up first, then updated.

### New

- **Close a bank account.** In **Settings**, under **Funds and places**, an account that holds nothing can be closed. It is no longer offered, and nothing can be recorded in it. Its old entries stay in the books and the statements. You can reopen it.
- **Rename a place**, or correct its bank and the last 4 digits of its number. Statements print the new name.
- The manual now says how to [move to another bank](https://felexion.github.io/orgfin/manual/settings#move-to-another-bank).

### Changed

- When a bank account is empty and another has the money, forms offer the one with the money first.

### Limits

- The limits of 0.3.0-alpha.7 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.7]

The seventh test version, and the last part of the 0.3.0 plan as first made. Books made with earlier versions open in it. OrgFin makes a backup first, then updates them. They can't be opened with an earlier version afterwards.

### New

- **OrgFin can install its own updates.** **Check for updates** on the Help page now has **Install it**. OrgFin downloads the update, backs up the books, and opens again as the new version. It never does this without asking, and never during an enrollment session.
- **Signed updates.** OrgFin installs only a file that was signed with the project's update key.
- **macOS and Linux.** A `.dmg` for Macs, and an `.AppImage` and a `.deb` for Linux.

### Changed

- If a new version can't update the books, OrgFin puts them back as they were.

### Limits

- Versions before this one can't update themselves. Install this one by hand.
- The macOS and Linux versions are best effort. They are started on GitHub's machines, but nobody has used them for real work. macOS warns that Apple has not checked the app.
- A `.deb` is updated by hand.
- The other limits of 0.3.0-alpha.6 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.6]

The sixth test version on the way to 0.3.0. Books made with earlier versions open in it. OrgFin makes a backup first, then updates them. They can't be opened with an earlier version afterwards.

### New

- **Turn over to new officers.** When you end the school year, choose **New officers take over**. All leftover money goes to Funds from the Previous Administration, which needs a resolution to spend. OrgFin prints a Turnover Report to sign, then lists what is left: a new passphrase, a new sign-in and a backup for the new Treasurer.
- **Calendar.** Receipts, liquidation reports, promissory notes, enrollment, the deposit, the end of the semester and your meetings, by month or as a list. Click one to open its record.
- **Save for a phone.** One `.ics` file adds the deadlines to a phone calendar. It names no member and no payee. It does not sync.
- **Due this week** on the Overview, and a reminder for overdue promissory notes. Each reminder has a button that opens its record.

### Changed

- The Overview reminds you about receipts and liquidation reports only when they are overdue. Those due soon are under **Due this week**, and later ones are on the **Calendar**.

### Limits

- A turnover is part of ending a school year. If the Treasurer changes in the middle of one, change the name in **Settings**.
- A turnover can't be undone, except by restoring the backup made just before.
- The phone file does not update by itself. Save a new one when dates change.
- The other limits of 0.3.0-alpha.5 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.5]

The fifth test version on the way to 0.3.0. Books made with earlier versions open in it. OrgFin makes a backup first, then updates them. They can't be opened with an earlier version afterwards.

### New

- **Development plan.** Enter the semester's projects by committee, with their budget lines and funds, on the new **Projects** page. Adopting the plan sets every budget at once, and OrgFin prints it for signing.
- **Budget against actual.** Each project shows its budget, what was released, returned and liquidated, and what is not spent. Overspent projects are marked.
- **Audit packet.** Open a resolution to get one PDF with the signed resolution, the DV, the receipts and the liquidation report in order. A cover page lists them, and says what is missing.
- **Treasurer's Report for a meeting**, under **Statements**. It is already filled in with the cash, collections, spending, funds, budgets, open expenses and unpaid notes since the last report. It names no member who owes.

### Changed

- Projects moved from the **Resolutions** page to the **Projects** page.

### Limits

- A plan's budgets can't be undone one by one. Reopen the plan with a reason, or change one project's budget by resolution.
- A damaged PDF, or one with a password, can't be put in an audit packet. The cover names it.
- The other limits of 0.3.0-alpha.4 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.4]

The fourth test version on the way to 0.3.0. Books made with earlier versions open in it. OrgFin makes a backup first, then updates them. They can't be opened with an earlier version afterwards.

### New

- **Count the cash on any day**, by bill and coin, on the new **Cash and passbook** page. OrgFin shows if it is over or short.
- **Check the passbook** against the books. Tick what the passbook does not show yet, and OrgFin tells you what it should say.
- **Record bank interest, withholding tax and charges.**
- **Statement of Cash Flows** for the semester, a quarter or any dates. Every row has a note that lists the entries behind it, and it shows the actual cash from your last count and passbook check.
- **Fund Movement Report** for the same dates: what each fund started with, received, spent and ended with.
- **Receipt booklets.** List each booklet once. OrgFin offers the next number for fees, fines, notes and other income, lists skipped numbers, and reminds you when 10 or fewer are left. You can record a spoiled receipt outside an enrollment session too.

### Changed

- **Record income** has its own places for the receipt number and who paid. A reference is needed only when there is no receipt.
- **End dates are optional.** You no longer need to know when a semester or school year ends. The **Semesters** page has two buttons, **End the semester** and **End the school year**, and the day you use one becomes the end.
- The checklist before ending a semester reminds you to check the passbook.

### Check after updating

- Add the booklets you are using on the **Receipt booklets** page, with the day you started each one.
- Receipt numbers that you typed as the reference of other income before this version are not counted in a booklet. Skipped numbers may include them.

### Limits

- A cash count or passbook check can't be edited. Remove it and check again.
- The other limits of 0.3.0-alpha.3 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.3]

The third test version on the way to 0.3.0. Books made with earlier versions open in it. OrgFin makes a backup first, then updates them. They can't be opened with an earlier version afterwards.

### New

- **Pay someone back** who already paid with their own money. Enter their receipts, then issue the DV as usual. OrgFin prints a numbered Reimbursement Expense Receipt for them to sign.
- **Pay for spending above the release.** The excess gets a new resolution and its own DV, and the liquidation report shows both payments.
- **Acknowledgement Receipts** for sellers who can't issue an official receipt.
- **Petty Cash** has its own page. A resolution sets it up or refills it, and each purchase needs only a numbered voucher. You can attach the receipts to the voucher and be reminded when to refill.

### Changed

- Cash can no longer be moved into Petty Cash from **Income and deposits**. Use the **Petty Cash** page, which asks for the resolution.

### Check after updating

- Cash that is already in Petty Cash has no budget yet, so vouchers can't use it. Set up petty cash with its resolution. OrgFin counts the cash already there first.

### Limits

- A petty cash voucher can't be edited. Void it and issue a new one.
- The other limits of 0.3.0-alpha.2 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.2]

The second test version on the way to 0.3.0. Books made with earlier versions open in it. OrgFin makes a backup first, then updates them. They can't be opened with an earlier version afterwards.

### New

- **Close a semester** on the new **Semesters** page. A checklist shows what is unfinished, you count the cash one last time, and you enter the next semester's dates, fees and expected members. OrgFin makes a backup before it closes.
- **Leftover money** moves to Funds from the Previous Semester. The next semester has the same funds.
- **Look at a closed semester** at any time. You can read it and print from it, but not change it.
- **Unpaid notes, fines and fees** stay with the member, still block a clearance, and can be collected in the new semester.

### Changed

- The terms, privacy notice and data privacy checklist no longer have a draft notice.

### Limits

- A closed semester can't be opened again to change it, except by restoring the backup made before closing.
- Turning over to new officers has no report yet. A new academic year starts with the same officers, and you change them in Settings.
- The other limits of 0.2.0-alpha.1 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.3.0-alpha.1]

The first of several test versions on the way to 0.3.0. Books made with 0.2.0 open in it. OrgFin makes a backup first, then updates them. They can't be opened with 0.2.0 afterwards.

### New

- **Courses.** List any number of courses, each with its own tracks, during setup or in Settings. The course is on each member and each semester's enrollment, in the lists and their filters, and on the member list, promissory notes, clearances and statements. The member list and the enrollment session count members by course, and the Excel imports read it.
- **Set the course of many members** at once, on the Members page. Members from 0.2.0 have no course yet.
- **Sort any list** by clicking its column headings. Each list remembers its order.
- **Search** with Ctrl+K also finds booklet receipts, promissory notes and events, and opens the resolution you choose.
- **Terms, privacy and licenses** under Help and on the website, with a data privacy checklist for the organization.
- **A privacy notice for members** to print, with your contact and how long you keep details.
- **A member's data:** save a copy of everything recorded about one member, and remove a former member's details once the years you set have passed and nothing is owed.

### Fixed

- Closing an expense now returns what is left of its budget to the fund. Before, the Funds page showed less **Free to budget** than there was. Expenses you already closed are corrected when the books are updated.

### Check after updating

- List your courses in **Settings**, then match the tracks you typed by hand.
- Set the contact and the years in **Settings**, under **Privacy**, before you print the notice.

### Limits

It still holds one semester, and the limits of 0.2.0-alpha.1 below still apply. Keep your paper records. The books on the computer are not encrypted.

## [0.2.0-alpha.1]

The first published version. It is a test version for Windows, for student organization treasurers who want to try OrgFin and say what is wrong with it.

### Before you use it

- **Keep your paper records.** Don't let OrgFin be the only copy of anything yet.
- **It holds one semester.** The semester chosen during setup is the only one until closing a semester is built.
- **The books on the computer are not encrypted.** The username and password only lock the screen. Anyone who can use your Windows account can read the file. Backups are encrypted.
- **One computer and one username.** Books don't sync between laptops.
- **The installer is not signed.** Windows warns about an unknown publisher. Choose **More info**, then **Run anyway**, only if you downloaded it from this repository's releases page.

### What to try

- Set up an organization, its officers, funds and opening balances.
- Collect enrollment payments, end the session, and print the Summary of Collection and the member list.
- Record attendance at an event, then collect or waive the fines, or import them from Excel.
- Issue a promissory note, collect it, and print a clearance.
- Take one expense from a resolution through the Disbursement Voucher and the released cash to a closed liquidation report.
- Set a backup passphrase, save a backup, and restore it.

### Not built yet

Do these on paper for now.

- Reimbursements, spending above the released amount, and Petty Cash Vouchers
- Statement of Cash Flows and other financial reports
- Closing a semester and turning over to the next officers
- A calendar of deadlines
- Updates that install themselves. **Check for updates** only tells you that a newer version exists.
- macOS and Linux

### Report a problem

Open an issue at https://github.com/felexion/orgfin/issues. Issues are public, so use invented data in pictures, and leave out real names, student IDs and amounts. Never attach your books or a backup.

The installation guide and the user manual are at https://felexion.github.io/orgfin/.

OrgFin was created by Philip Bentoso, who designs and maintains it. The code is written with heavy AI assistance, and the README says how.
