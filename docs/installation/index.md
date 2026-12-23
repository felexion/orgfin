<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Install on Windows

::: warning No version is released yet
OrgFin has no published installer today. When there is one, it will be on the [releases page](https://github.com/felexion/orgfin/releases), and the steps below apply to it. Until then you can [build it from source](./build).
:::

## What you need

- Windows 11, or Windows 10 version 1803 or later.
- A Windows account of your own, with a password. The books are kept in that account's folder.
- A PDF viewer. Microsoft Edge, which comes with Windows, is enough.

You don't need an administrator password. OrgFin installs for the current user only.

An internet connection is needed only to download the installer, and during installation if the computer is missing Microsoft's WebView2 runtime. Up-to-date Windows computers already have it. After that OrgFin works offline. It connects to the internet only when you click **Check for updates**.

### macOS and Linux

There is no version for them. Builds are planned for v1.0 on a best-effort basis, and nothing has been tested there yet.

## Install it

1. Download the installer from the [releases page](https://github.com/felexion/orgfin/releases). Its name ends in `-setup.exe`. Don't use a copy from a chat or another site.
2. If you like, check the file: run `Get-FileHash` on it in PowerShell and compare the result with `SHA256SUMS.txt` on the releases page.
3. Open the file. Windows shows a blue **Windows protected your PC** message. See below before you go on.
4. Read and accept the license, choose the folder, and finish the installer.
5. Open **OrgFin** from the Start menu.

## The SmartScreen warning

The installer is not signed, because a signing certificate costs money every year. Windows therefore can't say who made it, and SmartScreen reports an **unknown publisher**.

If you downloaded the file from OrgFin's own releases page, choose **More info**, then **Run anyway**. If it came from anywhere else, delete it.

On a computer managed by a school or office, **Run anyway** may be missing. Ask whoever manages it, or use your own laptop.

## Next

[Create your sign-in and set up the organization](/manual/setup). To try OrgFin without touching real records first, see [Practice books](./build#practice-books).
