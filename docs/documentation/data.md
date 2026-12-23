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
| `attachments` | issued DVs, attached files and letterhead images |
| `backups` | automatic backups |
| `login.json` | the username and a hash of the password |
| `viewed` | copies opened for viewing, emptied when OrgFin locks or starts |

Don't edit these files or keep the folder in a synced drive. Use a backup to move the books.

OrgFin connects to the internet only when you click **Check for updates** on the Help page. It then asks GitHub for the newest version, and sends nothing about you or the organization. There is no account, no cloud copy and no usage reporting.

## What the password protects

The username and password lock the screen. They keep someone who picks up the laptop out of the app.

::: warning The books are not encrypted on the computer
Anyone who can use your Windows account can read `orgfin.sqlite` without OrgFin. Keep a password on the Windows account. Encrypting the books with the OrgFin password is planned.
:::

The password itself is never stored, only an Argon2id hash of it.

## What a backup holds

A backup is one `.orgfin` file with the books, the issued DVs, the attached files and the letterhead images. It does not hold the username and password.

It is encrypted with the backup passphrase in the open [age](https://age-encryption.org) format. OrgFin checks the books before making a backup and reads the file back after writing it.

The passphrase is kept in Windows Credential Manager on your computer and printed on the recovery sheet. **If both are lost, nobody can open the backups**, including the makers of OrgFin.

Automatic backups are made when an enrollment session ends, before a restore, and before a new version changes the books. The newest 10 are kept on the same computer, so they don't help if the laptop is lost. Before a passphrase is set, no encrypted backup can be made.

## Members' personal information

Student IDs, names, year levels and payments are personal information under the Data Privacy Act of 2012 (RA 10173).

- Tell students what is recorded and why. The member form shows a short notice you can read to them.
- They may ask to see or correct their details. Use **Edit** in the member list.
- The exported member list says whether each person paid in full or in part, never how much.
- An exported list is an ordinary file with no password. Give it only to the Secretary General and delete copies you no longer need.
- Scans you attach may hold personal information too, and they go into every backup.

Exporting one member's data and removing old members' details are planned for v1.0.

This page describes the software. It is not legal advice.
