---
title: "How to build OrgFin from source on Windows"
description: "Build OrgFin from its source code on Windows step by step, run it with practice books, and fix the common build errors."
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Build from source

This page turns the source code into an installer on your own Windows computer. It is for people who write software, or who want to try OrgFin before a version is released. If you only want to use OrgFin, [download the installer](/installation/) instead.

The commands are for PowerShell. They are the same on a Mac unless the page says otherwise.

::: danger Your build opens your real books
A copy that you build yourself uses the same books folder as the installed OrgFin. If your build is newer, it updates those books, and the older version can't open them afterwards. Set up [practice books](#practice-books) before you start it.
:::

## What you need

Install these in order. You need about 25 GB of free disk space, because the compiled Rust packages are large.

1. **[Git](https://git-scm.com/downloads)**, to download the code.
2. **[Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)**. In its installer, tick **Desktop development with C++**. Rust needs the linker and the Windows SDK that come with it.
3. **[Rust](https://rustup.rs)**. Run `rustup-init.exe` and accept the default choice, which must end in `windows-msvc`. The first `cargo` command in the repository downloads the exact version that `rust-toolchain.toml` names.
4. **[Node.js](https://nodejs.org)**, an LTS version.
5. **pnpm**, which downloads the packages for the screens. This installs the version that OrgFin's own checks use:

   ```powershell
   npm install -g pnpm@12.30.1
   ```

The app draws its window with Microsoft's WebView2, which up-to-date Windows computers already have. On a Mac, install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system in place of step 2.

Close PowerShell, open it again, and check that each tool answers with a version:

```powershell
git --version
rustc --version
node --version
pnpm --version
```

## Get the code

```powershell
git clone https://github.com/felexion/orgfin.git
cd orgfin
git switch develop
cd app
pnpm install
```

`develop` holds what comes next. For the last reviewed work, use `git switch main` instead. Run `pnpm install` again after you change branches or pull new code.

## Practice books

Set `ORGFIN_DATA_DIR` to an empty folder and OrgFin keeps its books there. They get their own sign-in and backup passphrase, and never touch the real ones. In PowerShell:

```powershell
$env:ORGFIN_DATA_DIR = "$HOME\orgfin-practice"
```

The setting lasts until that PowerShell window is closed, and works only for programs started from it. It also works with an installed copy, when you start OrgFin from the same window. Opened from the Start menu, OrgFin uses the real books.

## Run it without installing

In the `app` folder, in the window where you set the practice books:

```powershell
pnpm tauri dev
```

The first start compiles every Rust package and can take many minutes. Later starts compile only what changed. While it runs, a change to a screen shows at once, and a change to the Rust code rebuilds and restarts the app. Press `Ctrl+C` in PowerShell to stop it.

Only one copy of OrgFin runs at a time. If it is already open, a second start brings that window forward. Close the installed OrgFin first, or you will be looking at the wrong one.

## Build the installer

In the `app` folder:

```powershell
pnpm tauri build
```

This collects the license texts, builds the screens, compiles the app with full optimization and packs the installer. A clean build takes about 16 minutes on GitHub's Windows machines. The first build also downloads NSIS, the tool that packs the installer, so stay online.

When it is done, it prints where the installer is. In the repository folder, not in `app`:

| File | What it is |
| --- | --- |
| `target\release\bundle\nsis\OrgFin_<version>_x64-setup.exe` | The installer |
| `target\release\OrgFin.exe` | The app itself, without an installer |

To open the folder from `app`:

```powershell
explorer ..\target\release\bundle\nsis
```

On a Mac the installer is in `target/release/bundle/dmg`.

Your installer replaces an installed OrgFin, because Windows sees both as the same app. To try the build without installing it, run `..\target\release\OrgFin.exe` from the window where you set the practice books. `OrgFin.exe` run this way doesn't install updates. An installed copy can, and an update replaces your build with the published version.

## Run the tests

The accounting is tested without the desktop app. In the repository folder:

```powershell
cargo test
```

The screens have their own checks. In the `app` folder:

```powershell
pnpm check          # formatting, lints and types
pnpm test
```

The desktop shell has a few tests too. They need the built screens, so run this in the `app` folder:

```powershell
pnpm build
cargo test -p orgfin-desktop
```

GitHub runs all of these on every pull request, with `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`.

## If something fails

Read the first error, not the last one. The lines after it are often caused by it.

| Message | What to do |
| --- | --- |
| `pnpm.ps1 cannot be loaded because running scripts is disabled on this system` | Run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` once, or type `pnpm.cmd` in place of `pnpm`. |
| `pnpm`, `cargo` or `rustc` `is not recognized` | Close PowerShell and open it again. If it stays, that tool is not installed. |
| ``linker `link.exe` not found`` | The C++ Build Tools are missing. Install them with **Desktop development with C++** ticked, then open a new PowerShell. |
| `rustc … is not supported by the following package` | Rust was not installed with `rustup`, so it ignores `rust-toolchain.toml`. Install it from [rustup.rs](https://rustup.rs). |
| ``The `frontendDist` configuration is set to … but this path doesn't exist`` | The screens are not built. Run `pnpm build` in the `app` folder, then try again. |
| `Found another Vite dev process for this project` or `Port 1420 is already in use` | Another `pnpm tauri dev`, or another program, is using the address the screens need. Stop it with `Ctrl+C` in its window. |
| `failed to remove file …OrgFin.exe` and `Access is denied` | The app you built is still open. Close it and build again. |
| `Command "tauri" not found` or `No package.json found` | You are in the repository folder. Run `cd app` first. |
| `There is not enough space on the disk` | Run `cargo clean` in the repository folder. It deletes `target`, with any installer in it, and the next build starts from nothing. |

If it still fails, [open an issue](https://github.com/felexion/orgfin/issues) with the command, the first error, and the versions from [What you need](#what-you-need).

## The update key

This is for the maintainer. OrgFin installs an update only if it was signed with a private key that matches the public key inside the app. Do this once, before the first release that should update itself.

1. In the `app` folder, make the two keys. Choose a long password when asked. Nothing shows while you type it.

   ```powershell
   pnpm tauri signer generate -w "$HOME\orgfin-update.key"
   ```

   Write `$HOME`, not `~`. PowerShell may not turn `~` into your home folder, and the private key would then land inside the repository.

2. Copy the text of `orgfin-update.key.pub` into `plugins.updater.pubkey` in `app/src-tauri/tauri.conf.json`, and merge that. The public key is not a secret.
3. In the repository's settings on GitHub, under **Secrets and variables**, **Actions**, add two secrets: `TAURI_SIGNING_PRIVATE_KEY` with the text of `orgfin-update.key`, and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
4. Keep the private key and its password in two safe places away from the computer, and never in the repository. Keep the password apart from the key.
5. Test each copy of the private key. Sign any file with it, and type the password when asked:

   ```powershell
   "test" | Set-Content "$HOME\orgfin-test.txt"
   pnpm tauri signer sign -f "<path to the copy>" "$HOME\orgfin-test.txt"
   ```

   It says that the file was signed. Then delete `orgfin-test.txt` and `orgfin-test.txt.sig`.

::: danger
If the private key or its password is lost, copies that are already installed can't update themselves again. Everyone has to install the next version by hand. If someone else gets it, they can sign files that OrgFin accepts.
:::

From then on, the draft release that a version tag makes has a `latest.json` with the signatures. If a signature does not match the public key, no draft is made. Without a public key the draft is made as before, and OrgFin offers only the download page.

## Work on this site

```sh
cd docs
pnpm install
pnpm dev
```

Pull requests go to the `develop` branch.
