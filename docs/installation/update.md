---
title: "How to update or uninstall OrgFin"
description: "Update OrgFin from the Help page or by hand without losing the books, and uninstall it without deleting your records by accident."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Update or uninstall OrgFin

## Update OrgFin

After you sign in, OrgFin looks for a newer version. If there is one, a notice at the top of the page says so, except while an enrollment session is open. You decide if and when to install it.

To look for one yourself, open **Help** and click **Check for updates**. To stop the check after signing in, clear **Look for a new version when I sign in** there. OrgFin works without the internet and says nothing when it can't connect.

### Let OrgFin install it

1. End the enrollment session, if one is open. OrgFin doesn't update during one.
2. Click **See what changed** and read it, then click **Back up and install**.
3. OrgFin downloads the update, makes a backup, closes, and opens again as the new version.
4. Sign in, and compare the fund balances with what they were.

The backup is in the `backups` folder, so you need a [backup passphrase](/manual/backup) first. OrgFin installs only a file that was signed with the project's own update key. It refuses any other.

If OrgFin offers only the download page, that version has to be installed by hand. This is so for releases without signed files. Versions before `0.3.0-alpha.7` can't update themselves at all.

### Install it by hand

**Open the download page** takes you to the installer.

1. In OrgFin, open **Backup** and choose **Save a backup**. Keep the file on a USB drive.
2. Close OrgFin.
3. Run the newer installer. Your books stay where they are.
4. Open OrgFin and compare the fund balances with what they were.

If the new version changes how the books are stored, OrgFin makes its own copy first and keeps it in the `backups` folder. It does this before it changes anything. If the books can't be changed, OrgFin puts them back as they were and says so. Install the version you had before, and [report it](/manual/problems#report-a-problem).

An older version can't open books that a newer one has changed.

To use OrgFin on another laptop, see [Move the books to another computer](/manual/move).

## Uninstall OrgFin

Save a backup first. Then open Windows **Settings**, **Apps**, **Installed apps**, find **OrgFin** and choose **Uninstall**.

::: danger The uninstaller can delete the books
The uninstaller has a box for deleting the application data. Leave it empty unless you really want the records gone. Ticking it removes the books and the automatic backups kept with them.
:::

When the data is kept, it stays in its [folder](/documentation/data#where-the-books-are), and installing OrgFin again finds it.

On a Mac, drag OrgFin from **Applications** to the Trash. This leaves the books.
