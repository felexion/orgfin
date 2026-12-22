# orgfin

A free, open-source offline desktop app for a student org's treasurer.

OrgFin keeps a student organization's books with strict fund accounting, generates its financial documents (disbursement vouchers, liquidation reports, receipts, statements), and runs the enrollment collection table. It ships with the JITS (MSU-General Santos) workflow as its default and is configurable for other organizations.

Status: `v0.2.0-alpha` in development, Windows only. It takes one expense from resolution to released cash with a printed Disbursement Voucher, runs enrollment days, exports the member list for the Secretary General, and keeps scans with resolutions and expenses. Liquidation and promissory notes are not in it yet, so keep paper records beside it. See `docs/v1-cut-line.md`.

## Repository layout

- `crates/orgfin-db`: SQLite schema (ordered migrations), the money API (`postings`) that computes every split and fund routing, the ledger guard that re-checks each entry, and document numbering.
- `crates/orgfin-app`: everything the app does, without a window: setup, resolutions and budgets, expenses, enrollment sessions, the member list, attached files, the Typst templates, sign-in, and encrypted backups.
- `app`: the desktop app. React screens in `app/src`, the Tauri shell in `app/src-tauri`.
- `docs/schema.md`: how the data model works and the pressure tests behind it.
- `docs/v1-cut-line.md`: what ships in which release.

## Development

The accounting needs only a stable Rust toolchain (1.95 or later):

```sh
cargo test
```

The desktop app also needs Node.js LTS, pnpm, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for Windows:

```sh
cd app
pnpm install
pnpm check         # formatting, lints and types
pnpm test
pnpm tauri dev     # run the app
pnpm tauri build   # installer in target/release/bundle/nsis
```

Set `ORGFIN_DATA_DIR` to an empty folder to try things on practice books. They get their own backup passphrase and never touch the real ones.

## Installing the alpha

The installer is not signed, so Windows SmartScreen warns about an unknown publisher. Choose **More info**, then **Run anyway**, only if you got the file from this repository's releases page. It installs for the current user and needs no administrator password. It downloads Microsoft's WebView2 runtime if the computer doesn't have it; OrgFin itself makes no network connections.

## Signing in

OrgFin asks for a username and password every time it opens, and **Lock** closes the books without closing the app. This is a screen lock. It does not encrypt the database, so anyone who can use the Windows account can still read the file. Encrypting it with the same password is planned.

The username and an Argon2id hash of the password are in `login.json` in the data folder, and are not part of a backup. If you forget the password, choose **I forgot the password** and enter the backup passphrase from the recovery sheet. If no passphrase was ever set, close OrgFin and delete `login.json`; it then asks for a new username and password.

## Your data

The books live in `%APPDATA%\io.github.felexion.orgfin` as an ordinary, unencrypted SQLite database, readable by anyone who can use that Windows account. Backups (`.orgfin`) are encrypted with a passphrase in the [age](https://age-encryption.org) format. The passphrase is kept in Windows Credential Manager and printed on a recovery sheet for the Adviser. If both are lost, nobody can open the backups.

Member records are personal information under the Data Privacy Act of 2012 (RA 10173). The exported member list shows who enrolled and whether they paid in full or in part, never the amounts. Exports are ordinary files: give them only to the Secretary General and delete the copies you no longer need.

## Use of AI

OrgFin is written with heavy AI assistance, and this section says how.

- **Tool:** Claude Code, using Anthropic's Claude models (Claude Opus 5.5 at the time of writing).
- **What the AI writes:** most of the source code, tests, SQL migrations and documentation, working from requirements and design decisions set by the maintainer.
- **What the maintainer does:** sets the requirements, makes every design decision, reviews every pull request, and merges. Nothing reaches `main` without the maintainer's review.
- **How to tell:** commits written with AI carry a `Co-Authored-By: Claude` trailer, and pull requests opened by the AI say so in their description.
- **Responsibility:** the maintainer is responsible for what ships. Report bugs through GitHub issues as you would for any project.

Real people's names, signatures and records from the organizations OrgFin was modeled on are never used in this repository. Sample data uses invented people.

## Contributing

Pull requests go to the `develop` branch. `main` holds reviewed releases.

## License

Copyright (C) 2026 OrgFin contributors.

OrgFin is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. See `LICENSE`. Documentation under `docs/` is licensed CC BY-SA 4.0.

Every source file carries `SPDX-License-Identifier: GPL-3.0-or-later`. The bundled Arimo font is under the SIL Open Font License 1.1 (`crates/orgfin-app/fonts/OFL.txt`), and so are the bundled Geist fonts (`app/public/licenses/geist-OFL.txt`).
