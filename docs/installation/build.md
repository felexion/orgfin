<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Build from source

This is for people who write software, or who want to try OrgFin before a version is released.

## What you need

- [Rust](https://rustup.rs) 1.95 or later
- [Node.js](https://nodejs.org) LTS
- [pnpm](https://pnpm.io/installation)
- The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. On Windows they include Microsoft's C++ Build Tools

## Build the installer

```sh
git clone https://github.com/felexion/orgfin.git
cd orgfin/app
pnpm install
pnpm tauri build
```

The installer is written to `target/release/bundle` in the repository folder: `nsis` on Windows, `dmg` on a Mac, `appimage` and `deb` on Linux. A copy that you build yourself doesn't install updates. The `main` branch holds reviewed work. `develop` holds what comes next.

## Run it without installing

```sh
pnpm tauri dev
```

Only one copy of OrgFin runs at a time. If it is already open, a second start brings that window forward.

## Practice books

Set `ORGFIN_DATA_DIR` to an empty folder and OrgFin keeps its books there. They get their own sign-in and backup passphrase, and never touch the real ones. In PowerShell:

```powershell
$env:ORGFIN_DATA_DIR = "$HOME\orgfin-practice"
pnpm tauri dev
```

The setting lasts until that PowerShell window is closed. It also works with an installed copy, when you start OrgFin from the same window.

## Run the tests

The accounting is tested without the desktop app:

```sh
cargo test          # in the repository folder
```

```sh
cd app
pnpm check          # formatting, lints and types
pnpm test
```

## The update key

This is for the maintainer. OrgFin installs an update only if it was signed with a private key that matches the public key inside the app. Do this once, before the first release that should update itself.

1. In the `app` folder, make the two keys. Choose a password when asked.

   ```sh
   pnpm tauri signer generate -w ~/orgfin-update.key
   ```

2. Copy the text of `orgfin-update.key.pub` into `plugins.updater.pubkey` in `app/src-tauri/tauri.conf.json`, and merge that. The public key is not a secret.
3. In the repository's settings on GitHub, under **Secrets and variables**, **Actions**, add two secrets: `TAURI_SIGNING_PRIVATE_KEY` with the text of `orgfin-update.key`, and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
4. Keep the private key and its password in two safe places away from the computer, and never in the repository.

::: danger
If the private key is lost, copies that are already installed can't update themselves again. Everyone has to install the next version by hand. If someone else gets it, they can sign files that OrgFin accepts.
:::

From then on, the draft release that a version tag makes has a `latest.json` with the signatures. If a signature does not match the public key, no draft is made. Without a public key the draft is made as before, and OrgFin offers only the download page.

## Work on this site

```sh
cd docs
pnpm install
pnpm dev
```

Pull requests go to the `develop` branch.
