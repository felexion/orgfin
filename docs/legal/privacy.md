<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Privacy Notice of the app

Version 1, December 24, 2026

::: warning A draft, not legal advice
This text was drafted with AI help and no lawyer has reviewed it yet.
:::

This notice is about the OrgFin app and the people who make it. What an organization does with its members' details is in that organization's own notice, which OrgFin can [print](/manual/settings#privacy).

## In short

- The books stay on your computer.
- The people who make OrgFin receive nothing: no names, no amounts, no usage reports.
- OrgFin connects to the internet only when you click **Check for updates**.
- The books on the computer are not encrypted. Backups are.

## What is stored, and where

OrgFin stores what you type: the organization, its officers, its members, their payments, fines and notes, and the organization's money. It is all in one folder on your computer. [Data, privacy and backups](/documentation/data#where-the-books-are) lists the files.

The backup passphrase is kept in Windows Credential Manager. The password of the sign-in is not stored, only a hash of it.

::: danger The books are not encrypted on the computer
Anyone who can use your Windows account can read them without OrgFin. Keep a password on the Windows account, and don't lend the computer unlocked.
:::

## When OrgFin goes online

**Check for updates** asks GitHub for the newest version. GitHub sees your internet address, as every website does, and its own privacy statement applies. OrgFin sends nothing about you or your organization.

Links to websites open in your browser, and only when you click them. There is no account, no advertising and no tracking.

The installer may download the WebView2 runtime from Microsoft if the computer doesn't have it.

## Removing what is stored

You can remove one former member's details, as the [manual](/manual/settings#privacy) explains. Removing keeps the amounts, dates and receipt numbers, because the books must still add up.

Uninstalling OrgFin leaves the books on the computer. To delete them, delete the folder and every backup you made.

## Questions

Ask on the [project's page](https://github.com/felexion/orgfin/issues). It is public, so never post personal details there.
