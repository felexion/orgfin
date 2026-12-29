---
title: "How to install OrgFin on Windows, Mac or Linux"
description: "Download and install OrgFin on Windows, macOS or Linux, and get past the Windows protected your PC warning from SmartScreen."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Install OrgFin

::: warning Early test version
OrgFin is still being tested. Keep your paper records beside it, and read [what is not built yet](/documentation/status) before you rely on it.
:::

## What you need

On Windows, which is the system OrgFin is tested on:

- Windows 11, or Windows 10 version 1803 or later.
- A Windows account of your own, with a password. The books are kept in that account's folder.
- A PDF viewer. Microsoft Edge, which comes with Windows, is enough.

You don't need an administrator password. OrgFin installs for the current user only.

An internet connection is needed only to download the installer, and during installation if the computer is missing Microsoft's WebView2 runtime. Up-to-date Windows computers already have it. After that OrgFin works offline. It connects to the internet only when you click **Check for updates**, or install an update.

There are also versions for [a Mac](#install-it-on-a-mac) and [Linux](#install-it-on-linux).

## Install it on Windows

1. Download the installer from the [releases page](https://github.com/felexion/orgfin/releases). Its name ends in `-setup.exe`. Don't use a copy from a chat or another site.
2. If you like, check the file: run `Get-FileHash` on it in PowerShell and compare the result with `SHA256SUMS.txt` on the releases page.
3. Open the file. Windows shows a blue **Windows protected your PC** message. See [the SmartScreen warning](#windows-protected-your-pc-the-smartscreen-warning) before you go on.
4. Read and accept the license, choose the folder, and finish the installer.
5. Open **OrgFin** from the Start menu.

## Windows protected your PC: the SmartScreen warning

The installer is not signed, because a signing certificate costs money every year. Windows therefore can't say who made it, and SmartScreen reports an **unknown publisher**.

If you downloaded the file from OrgFin's own releases page, choose **More info**, then **Run anyway**. If it came from anywhere else, delete it.

On a computer managed by a school or office, **Run anyway** may be missing. Ask whoever manages it, or use your own laptop.

## Install it on a Mac

::: warning Best effort
The macOS and Linux versions are built and started by a machine on GitHub. No treasurer has used them for real work yet. Try yours with [practice books](./build#practice-books) first, and print one voucher.
:::

It needs macOS 13.3 or later, on an Apple or Intel Mac.

1. Download the file that ends in `.dmg` from the [releases page](https://github.com/felexion/orgfin/releases).
2. Open it and drag **OrgFin** into **Applications**. Always open it from there, because it can't update itself anywhere else.
3. Open OrgFin. The Mac refuses, because Apple has not checked the app. That check costs money every year.
4. Open **System Settings**, **Privacy & Security**, scroll down to **Security** and click **Open Anyway**. The button is there for about an hour after you tried to open the app.

Do this only with a file from OrgFin's own releases page.

## Install it on Linux

It needs a 64-bit Intel or AMD computer, with Ubuntu 22.04, Debian 12 or a newer system. There are two files on the [releases page](https://github.com/felexion/orgfin/releases):

- **`.AppImage`** runs without installing. Allow it to run as a program in its file properties, then open it. It can [update itself](./update).
- **`.deb`** is for Ubuntu, Debian and similar systems. Open it with the software installer, or run `sudo apt install ./OrgFin_….deb`. Update it by installing the newer file.

The backup passphrase is saved in the system's keyring, such as GNOME Keyring or KWallet. Without one, OrgFin opens but can't save a passphrase, so it can't make backups. On Linux, dates may have to be typed as year-month-day, such as `2027-01-31`.

## Next

[Create your sign-in and set up the organization](/manual/setup). To try OrgFin without touching real records first, see [Practice books](./build#practice-books).
