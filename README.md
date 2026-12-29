<h1 align="center">
  <img src="assets/readme-banner.png" alt="OrgFin: Student Organization Finances Assistant" width="100%">
</h1>

<p align="center">
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-0.3.0--beta.1-b3541e" alt="Version 0.3.0-beta.1"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-1f8a5b" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS-1d6fa5" alt="Platforms: Windows and macOS">
  <br>
  <img src="https://img.shields.io/badge/Tauri-2-24C8D8?logo=tauri&amp;logoColor=white" alt="Tauri 2">
  <img src="https://img.shields.io/badge/React-19-087EA4?logo=react&amp;logoColor=white" alt="React 19">
  <img src="https://img.shields.io/badge/TypeScript-7-3178C6?logo=typescript&amp;logoColor=white" alt="TypeScript 7">
  <img src="https://img.shields.io/badge/Rust-1.95%2B-4b4b4b?logo=rust&amp;logoColor=white" alt="Rust 1.95 or later">
  <img src="https://img.shields.io/badge/SQLite-bundled-003B57?logo=sqlite&amp;logoColor=white" alt="SQLite, bundled">
</p>

OrgFin is a free, open-source, offline desktop app for a student organization's treasurer. It keeps the books with strict fund accounting, prints the financial documents, and runs the enrollment collection table. It ships with the JITS (MSU-General Santos) workflow as its default and is configurable for other organizations.

OrgFin was created by Philip Bentoso, who designs and maintains it.

> **Beta.** `v0.3.0-beta.1` has every feature planned for 1.0.0, and gets only fixes from here. It is for treasurers who want to try OrgFin on Windows. The macOS build is best effort and hardly tried. Keep paper records beside it. [`CHANGELOG.md`](CHANGELOG.md) lists its limits.

## What it does

- **Expenses:** takes one expense from resolution to released cash, with a printed Disbursement Voucher.
- **Development plan:** the semester's projects by committee, printed to sign, with each budget compared with what was spent.
- **Liquidation:** records the receipts, takes back unspent cash, and prints the liquidation report.
- **Reimbursements:** pays back someone who paid first or spent above the release, with a numbered receipt to sign.
- **Petty cash:** set up by resolution, then spent with numbered vouchers that never go over the budget.
- **Cash and passbook:** compares the books with a cash count or the passbook on any day, and records bank interest and charges.
- **Statements:** prints the Statement of Cash Flows and the movement of each fund for any dates, with notes made from the records.
- **Meeting report:** a Treasurer's Report that is already filled in, from the last meeting to today.
- **Audit packets:** one PDF for each resolution, with its DV, receipts and liquidation report in order.
- **Receipt booklets:** offers the next number, lists skipped ones, and says when the booklets are nearly used up.
- **Transfers between funds:** moves money from one fund to another by resolution, with the exact amounts it states.
- **Strict funds:** computes every split and fund routing, and checks each entry again before it is saved.
- **Enrollment days:** runs collection sessions, with expected against counted cash at the end of each.
- **Events and fines:** records who missed a sign-in or sign-out, collects or waives the fines, and imports an Excel fines sheet.
- **Promissory notes and clearance:** tracks who still owes, takes on-time and late payments, and prints the Financial Clearance.
- **Member list:** exports who enrolled for the Secretary General, as Excel or PDF, without amounts.
- **Courses:** any number of them, each with its own tracks, on every list and printed form.
- **Members' data:** prints a privacy notice, gives a member a copy of their data, and removes old details when they are no longer needed.
- **Ending a semester or school year:** checks what is unfinished, moves the leftovers to the next semester, and keeps the old one to read and print.
- **Turnover:** hands the money and the books to new officers, with a printed report to sign.
- **Deadlines:** a calendar made from the records, reminders on the first page, and a file for a phone calendar.
- **Attached files:** keeps scans with resolutions, expenses and petty cash vouchers.
- **Help:** has the user manual inside the app, without the internet.
- **Updates:** says when a newer version is out and what it changes, then installs it when you agree, after a backup, and only if the project signed it.
- **Encrypted backups:** saves the books to one file that only the backup passphrase opens.
- **Your organization's look:** its own logo and accent color, on light or dark.

## Documentation

The installation guide, the documentation and the user manual are at <https://felexion.github.io/orgfin/>. The pages people need most:

- [Install OrgFin](https://felexion.github.io/orgfin/installation/)
- [Set up the books](https://felexion.github.io/orgfin/manual/setup)
- [Make a Disbursement Voucher (DV)](https://felexion.github.io/orgfin/manual/expenses)
- [Record enrollment payments](https://felexion.github.io/orgfin/manual/enrollment)
- [Make a liquidation report](https://felexion.github.io/orgfin/manual/liquidation)
- [End a semester or school year](https://felexion.github.io/orgfin/manual/semesters)
- [Fix a problem](https://felexion.github.io/orgfin/manual/problems) and [error messages](https://felexion.github.io/orgfin/manual/messages)
- [Ask ChatGPT, Claude or another AI](https://felexion.github.io/orgfin/manual/assistant), with the whole manual as one text file

[`docs/v1-cut-line.md`](docs/v1-cut-line.md) lists what ships when.

## Installing the beta

The installer is not signed, so Windows SmartScreen warns about an unknown publisher. Choose **More info**, then **Run anyway**, only if you got the file from this repository's releases page. It installs for the current user and needs no administrator password. It downloads Microsoft's WebView2 runtime if the computer doesn't have it; OrgFin itself connects only to GitHub, to see if a newer version is out after you sign in, and to download it if you choose to install it. You can turn the first off on the **Help** page.

The [installation guide](https://felexion.github.io/orgfin/installation/) also covers macOS.

## Signing in

OrgFin asks for a username and password every time it opens, and **Lock** closes the books without closing the app. This is a screen lock. It does not encrypt the database, so anyone who can use the Windows account can still read the file. Encrypting it with the same password is planned.

The username and an Argon2id hash of the password are in `login.json` in the data folder, and are not part of a backup. If you forget the password, choose **I forgot the password** and enter the backup passphrase from the recovery sheet. If no passphrase was ever set, close OrgFin and delete `login.json`; it then asks for a new username and password.

## Your data

The books live in `%APPDATA%\io.github.felexion.orgfin` as an ordinary, unencrypted SQLite database, readable by anyone who can use that Windows account. Backups (`.orgfin`) are encrypted with a passphrase in the [age](https://age-encryption.org) format. The passphrase is kept in Windows Credential Manager and printed on a recovery sheet for the Adviser. If both are lost, nobody can open the backups.

Member records are personal information under the Data Privacy Act of 2012 (RA 10173). The exported member list shows who enrolled and whether they paid in full or in part, never the amounts. Exports are ordinary files: give them only to the Secretary General and delete the copies you no longer need. OrgFin can give a member a copy of their data, and remove a former member's details after the years the organization sets.

The [Terms of Use](docs/legal/terms.md), the [Privacy Notice of the app](docs/legal/privacy.md) and a [data privacy checklist for the organization](docs/legal/organization.md) are also under Help in the app.

## Tech stack

| Concern | Choice |
| --- | --- |
| Desktop shell | [Tauri 2](https://v2.tauri.app/) on Microsoft's WebView2 |
| Screens | React 19, TypeScript and [Mantine](https://mantine.dev/) |
| Accounting | Rust, with the ledger rules in their own crate |
| Storage | SQLite, in one local file |
| Documents | [Typst](https://typst.app/) templates rendered to PDF |
| Backups | [age](https://age-encryption.org) encryption |

## Project structure

```text
app/                 Desktop app
  src/               React screens
  src-tauri/         Tauri shell, app icons and installer settings
  icon.png           Source of the app icons
crates/orgfin-db/    SQLite schema (ordered migrations), the money API, the ledger
                     guard and document numbering
crates/orgfin-app/   Everything the app does, without a window: setup, resolutions,
                     expenses, enrollment, files, templates, sign-in and backups
docs/                Documentation site (VitePress): installation, documentation, user manual, legal pages
docs/schema.md       How the data model works and the pressure tests behind it
docs/v1-cut-line.md  What ships in which release
assets/              README banner
```

## Development

[Build from source](docs/installation/build.md) goes through this step by step on Windows, with the common errors.

The accounting needs only Rust. `rustup` installs the version in `rust-toolchain.toml` by itself:

```sh
cargo test
```

The desktop app also needs Node.js LTS, pnpm, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system:

```sh
cd app
pnpm install
pnpm check         # formatting, lints and types
pnpm test
pnpm tauri dev     # run the app
pnpm tauri build   # installer in target/release/bundle
```

The documentation site is separate from the app:

```sh
cd docs
pnpm install
pnpm dev           # preview with live reload
pnpm build         # also fails on dead links and outdated entity diagrams
pnpm entities      # redraw those diagrams after a new migration
```

It is published to GitHub Pages by `.github/workflows/docs.yml` when changes to `docs/` reach `main`.

Set `ORGFIN_DATA_DIR` to an empty folder to try things on practice books. They get their own backup passphrase and never touch the real ones.

To change the app icon, replace `app/icon.png`, run `pnpm tauri icon icon.png -o <empty folder>`, and copy the files listed under `bundle.icon` in the `tauri*.conf.json` files of `app/src-tauri` into `app/src-tauri/icons`.

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) says what is accepted during the beta, and how. Pull requests go to the `develop` branch, where `.github/workflows/checks.yml` tests them. `main` holds reviewed releases. Report a vulnerability as [`SECURITY.md`](SECURITY.md) says, not as an issue.

A version tag on `main`, such as `v0.3.0-beta.1`, builds the installers and their checksums into a draft release, with that version's section of `CHANGELOG.md` as the notes. The maintainer tries it, then publishes it. [The update key](docs/installation/build.md#the-update-key) says how releases are signed so that OrgFin can install them.

## Use of AI

OrgFin is written with heavy AI assistance, and this section says how.

- **Tool:** Claude Code, using Anthropic's Claude models (Claude Opus 5.5 and 5.6 at the time of writing).
- **What the AI writes:** most of the source code, tests, SQL migrations and documentation, working from requirements and design decisions set by the maintainer.
- **What the maintainer does:** sets the requirements, makes every design decision, reviews every pull request, and merges. Nothing reaches `main` without the maintainer's review.
- **How to tell:** commits written with AI carry a `Co-Authored-By: Claude` trailer, and pull requests opened by the AI say so in their description.
- **Responsibility:** the maintainer is responsible for what ships. Report bugs through GitHub issues as you would for any project.

Real people's names, signatures and records from the organizations OrgFin was modeled on are never used in this repository. Sample data uses an invented organization, people and amounts.

## License

Copyright (C) 2026 OrgFin contributors.

OrgFin is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. See `LICENSE`. Documentation under `docs/` is licensed CC BY-SA 4.0.

Every source file carries `SPDX-License-Identifier: GPL-3.0-or-later`. The bundled Arimo font is under the SIL Open Font License 1.1 (`crates/orgfin-app/fonts/OFL.txt`), and so are the bundled Geist fonts (`app/public/licenses/geist-OFL.txt`). The installer puts these, and the licenses of every other package in the app, in a `licenses` folder beside OrgFin.
