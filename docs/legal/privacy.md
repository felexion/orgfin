---
title: "Privacy Notice"
description: "What the OrgFin app stores on your computer, when it connects to the internet, and how to remove what it keeps."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Privacy Notice of the app

Version 2, December 29, 2026

This notice is about the OrgFin app and the people who make it. What an organization does with its members' details is in that organization's own notice, which OrgFin can [print](/manual/settings#print-the-privacy-notice) from **Settings**, under **Privacy**.

## In short

- The books stay on your computer.
- OrgFin runs on your computer and sends no records, telemetry or usage reports to its developers.
- OrgFin connects to the internet only to ask GitHub if a newer version is out, and to download it if you choose to install it. You can turn the asking off.
- The books on the computer are not encrypted. Backups are.

## What is stored, and where

OrgFin stores what you type: the organization, its officers, its members, their payments, fines and notes, the people and sellers it pays, the people who pay it, and the organization's money. The books are in one folder on your computer:

`%APPDATA%\io.github.felexion.orgfin`

The files in it are listed at [felexion.github.io/orgfin/documentation/data](https://felexion.github.io/orgfin/documentation/data#where-the-books-are).

**The backup passphrase** is saved in Windows Credential Manager, in the Windows account where it was set. On a Mac it is in the Keychain. OrgFin uses it to make backups and to print the recovery sheet again. This has two results:

- If you lose the printed sheet, you can get the current passphrase back in that Windows account. Open **Backup** and click **Print the recovery sheet again**.
- If you lose both the passphrase and that Windows account, the backups can't be opened by anyone, including the makers of OrgFin.

Only the current passphrase is saved. Backups made before you changed it need the old one, so keep the old sheet.

**The password of the sign-in** is not stored. OrgFin keeps only a hash of it, made with Argon2id, a slow function meant for passwords, and a random 16-byte salt. Each hash takes 19 MiB of memory and 2 passes, with 1 lane.

::: danger The books are not encrypted on the computer
Anyone who can use your unlocked Windows account can read them without OrgFin. They can also get the saved backup passphrase from Credential Manager, and open your backups with it. The OrgFin sign-in locks only the app's screen and stops neither. Keep a password on the Windows account, and don't lend the computer unlocked.
:::

## When OrgFin goes online

After you sign in, OrgFin asks GitHub for the newest version. It asks again when you click **Check for updates** on the **Help** page. GitHub sees your internet address, as every website does, and its own privacy statement applies. OrgFin sends nothing about you or your organization.

To stop the first, open **Help** and clear **Look for a new version when I sign in**. OrgFin then goes online only when you click.

If you click **Back up and install**, OrgFin downloads that version from GitHub in the same way. It never downloads or installs an update that you did not ask for.

Links to websites open in your browser, and only when you click them. There is no account, no advertising and no tracking.

On Windows, OrgFin draws its window with WebView2, made by Microsoft. The installer may download it if the computer doesn't have it, and it updates itself. Microsoft's own privacy statement covers it.

## Removing what is stored

You can remove one former member's details in **Settings**, under **Privacy**. The [manual](/manual/settings#print-the-privacy-notice) explains how. Removing keeps the amounts, dates and receipt numbers, because the books must still add up.

Uninstalling OrgFin leaves the books and the saved passphrase on the computer. To delete everything, delete the folder named above and every backup you made. Then open **Credential Manager** in Windows, choose **Windows Credentials**, and remove the entry that ends in **OrgFin backup passphrase**.

## Questions

Ask at [github.com/felexion/orgfin/issues](https://github.com/felexion/orgfin/issues). That page is public, so never post personal details there.
