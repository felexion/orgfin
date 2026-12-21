# orgfin

A free, open-source offline desktop app for a student org's treasurer.

OrgFin keeps a student organization's books with strict fund accounting, generates its financial documents (disbursement vouchers, liquidation reports, receipts, statements), and runs the enrollment collection table. It ships with the JITS (MSU-General Santos) workflow as its default and is configurable for other organizations.

Status: pre-release. Nothing is installable yet.

## Repository layout

- `crates/orgfin-db`: SQLite schema (ordered migrations), the ledger guard that every money posting goes through, and document numbering.
- `docs/schema.md`: how the data model works and the pressure tests behind it.
- `docs/v1-cut-line.md`: what ships in which release.

## Development

Requires a stable Rust toolchain.

```sh
cargo test
```

## License

Copyright (C) 2026 OrgFin contributors.

OrgFin is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. See `LICENSE`. Documentation under `docs/` is licensed CC BY-SA 4.0.

Every source file carries `SPDX-License-Identifier: GPL-3.0-or-later`.

The code in this repository is written with AI assistance (Claude, by Anthropic) and reviewed by the maintainer.
