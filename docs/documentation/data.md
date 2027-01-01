---
title: "Where the data is stored and what is encrypted"
description: "Where OrgFin keeps the books on your computer, what the password protects, what a backup file holds, and how members' data is handled."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Data, privacy and backups

## Where the books are

Everything is on your computer, in this folder:

```text
%APPDATA%\io.github.felexion.orgfin
```

| File or folder | What it holds |
| --- | --- |
| `orgfin.sqlite` | the books |
| `attachments` | issued documents, attached files and letterhead images |
| `backups` | automatic backups |
| `login.json` | the username and a hash of the password |
| `viewed` | copies opened for viewing, emptied when OrgFin locks or starts |

That is the folder on Windows. On a Mac it is `~/Library/Application Support/io.github.felexion.orgfin`.

Don't edit these files or keep the folder in a synced drive. Use a backup to move the books.

OrgFin connects only to GitHub. It asks for the newest version after you sign in, and when you click **Check for updates** on the Help page. It downloads an update only when you choose to install it. It sends nothing about you or the organization. You can turn off the check after signing in on the **Help** page. There is no account, no cloud copy and no usage reporting.

## What the password protects

The username and password lock the screen. They keep someone who picks up the laptop out of the app.

::: warning The books are not encrypted on the computer
Anyone who can use your Windows account can read `orgfin.sqlite` without OrgFin. Keep a password on the Windows account. Encrypting the books with the OrgFin password is planned.
:::

The password itself is never stored, only an Argon2id hash of it.

## What a backup holds

A backup is one `.orgfin` file with the books, the issued DVs, the attached files and the letterhead images. It does not hold the username and password.

It is encrypted with the backup passphrase in the open [age](https://age-encryption.org) format. OrgFin checks the books before making a backup and reads the file back after writing it.

The passphrase is kept in the credential store of your computer (Windows Credential Manager or the Mac's Keychain) and printed on the recovery sheet. **If both are lost, nobody can open the backups**, including the makers of OrgFin.

A backup holds at most 2 GB of books and files. OrgFin warns you on the Overview when they reach half of that.

Automatic backups are made when an enrollment session ends, before a semester closes, before a restore, before an update is installed, and before a new version changes the books. The newest 10, and every one made before a semester closed, are kept on the same computer, so they don't help if the laptop is lost. The Overview reminds you when there is new work and you have not saved a backup yourself for 14 days. Before a passphrase is set, no encrypted backup can be made.

## The calendar file

The `.ics` file from the [Calendar](/manual/calendar#see-the-deadlines-on-your-phone) is an ordinary file with no password. It has project names, meeting names and the amounts of notes that are due, but no name of a member or a payee. OrgFin only saves the file. It doesn't sync with any calendar.

## Members' personal information

Student IDs, names, courses, year levels and payments are personal information under the Data Privacy Act of 2012 (RA 10173).

- Tell students what is recorded and why. OrgFin [prints a notice](/manual/settings#print-the-privacy-notice) for them, and the member form shows a short one you can read out.
- They may ask to see, copy or correct their details. Use **Data** and **Edit** in the member list.
- The exported member list says whether each person paid in full or in part, never how much.
- An exported list is an ordinary file with no password. Give it only to the Secretary General and delete copies you no longer need.
- Scans you attach may hold personal information too, and they go into every backup.

### Removing old details

You set how many years to keep the details of a former member. After that, and only when nothing is owed, you can remove them for good.

| Removed | Stays |
| --- | --- |
| The name and the student ID | Every amount, date and receipt number |
| The explanations on notes | The name of the officer who approved each note |
| The stored PDFs of the member's notes, clearances and statements | Numbered lists already issued, printed papers and attached scans |
| | The course and year level of each semester, without a name |
| | Reasons that officers typed when they corrected an entry or waived a fine, in OrgFin's record of changes |

**Backups made before the removal still have everything, and restoring one brings the details back.** Delete the ones you no longer need.

The [checklist for the organization](/legal/organization) covers consent, sharing and a lost laptop. This page describes the software. It is not legal advice.
