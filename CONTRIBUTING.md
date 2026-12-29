<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Contributing to OrgFin

OrgFin is in beta. **Its features are frozen until version 1.0.0**, so only these are accepted:

- fixes for bugs and security problems
- corrections to the manual and the other pages
- tests

An idea for a new feature is welcome as an [issue](https://github.com/felexion/orgfin/issues). It waits until after 1.0.0.

## Report a problem

Use the [report form](https://github.com/felexion/orgfin/issues/new/choose). Issues are public. **Never attach real books, a backup, a member list, a printed document or a passphrase**, and leave out real names, student IDs and amounts. Show the problem with [practice books](https://felexion.github.io/orgfin/installation/build#practice-books).

Report a vulnerability privately, as [`SECURITY.md`](SECURITY.md) says.

## Send a fix

1. [Build OrgFin from source](docs/installation/build.md).
2. Start a branch from `develop`, and open the pull request against `develop`. `main` holds reviewed releases.
3. Add a test that fails without your fix.
4. Run the checks that GitHub will run: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` in the repository folder, then `pnpm check` and `pnpm test` in `app`.
5. If the fix changes what people see, change its page in `docs/manual` too, and add a line to `CHANGELOG.md`.
6. If AI wrote part of it, say so in the pull request.

By sending a pull request you agree to license your work as the rest of OrgFin is: GPL-3.0-or-later for code, CC BY-SA 4.0 for documentation.

## Rules that protect people's books

- **Never edit a migration that is already in `develop`.** Someone's books have run it. Add a new one in `crates/orgfin-db/migrations`, then run `pnpm entities` in `docs`.
- **Money moves only through `orgfin_db::postings`.** Don't write journal lines from anywhere else.
- **Old books must open.** `crates/orgfin-app/tests/books` holds practice books made with each published version, and a test opens them all. Never replace one.
- **Sample data is invented.** Use the Sample Computing Society that the tests use, and never the records of a real organization.

## For the maintainer: after publishing a version

Install the published version, make practice books with it, and set `correct horse battery` as the backup passphrase. Save a backup as `crates/orgfin-app/tests/books/<version>.orgfin`, and add it with its totals to `crates/orgfin-app/tests/upgrade.rs`.
