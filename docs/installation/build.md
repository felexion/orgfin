<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Build from source

This is for people who write software, or who want to try OrgFin before a version is released.

## What you need

- [Rust](https://rustup.rs) 1.95 or later
- [Node.js](https://nodejs.org) LTS
- [pnpm](https://pnpm.io/installation)
- The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for Windows, which include Microsoft's C++ Build Tools

## Build the installer

```sh
git clone https://github.com/felexion/orgfin.git
cd orgfin/app
pnpm install
pnpm tauri build
```

The installer is written to `target/release/bundle/nsis` in the repository folder. The `main` branch holds reviewed work. `develop` holds what comes next.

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

## Work on this site

```sh
cd docs
pnpm install
pnpm dev
```

Pull requests go to the `develop` branch.
