# orgfin

A free, open-source offline desktop app for a student org's treasurer.

OrgFin keeps a student organization's books with strict fund accounting, generates its financial documents (disbursement vouchers, liquidation reports, receipts, statements), and runs the enrollment collection table. It ships with the JITS (MSU-General Santos) workflow as its default and is configurable for other organizations.

Status: pre-release. Nothing is installable yet.

## Repository layout

- `crates/orgfin-db`: SQLite schema (ordered migrations), the money API (`postings`) that computes every split and fund routing, the ledger guard that re-checks each entry, and document numbering.
- `docs/schema.md`: how the data model works and the pressure tests behind it.
- `docs/v1-cut-line.md`: what ships in which release.

## Development

Requires a stable Rust toolchain.

```sh
cargo test
```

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

Every source file carries `SPDX-License-Identifier: GPL-3.0-or-later`.
