// SPDX-License-Identifier: GPL-3.0-or-later
//! OrgFin database layer.
//!
//! Holds the SQLite schema (as ordered migrations), connection setup, the
//! money rules (pro rata splits, fund routing) and the ledger guard. The app
//! posts money through the intents in [`postings`]; it never sends journal
//! lines. [`ledger::post_entry`] re-derives every entry's lines from its
//! source records and refuses one that balances but is routed wrong.

pub(crate) mod derive;
pub mod ledger;
pub mod numbering;
pub mod postings;
pub mod rules;

#[cfg(test)]
mod routing_tests;

use std::fmt;
use std::path::Path;

use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};

/// Migration scripts, in order. Never edit a script that has shipped in a
/// tagged release; add a new one instead.
pub const MIGRATION_SCRIPTS: &[&str] = &[
    include_str!("../migrations/0001_core.sql"),
    include_str!("../migrations/0002_collections.sql"),
    include_str!("../migrations/0003_enrollment_mode.sql"),
    include_str!("../migrations/0004_neutral_accent.sql"),
    include_str!("../migrations/0005_liquidation.sql"),
    include_str!("../migrations/0006_fines.sql"),
    include_str!("../migrations/0007_notes.sql"),
    include_str!("../migrations/0008_members.sql"),
    include_str!("../migrations/0009_closing.sql"),
    include_str!("../migrations/0010_spending.sql"),
    include_str!("../migrations/0011_statements.sql"),
    include_str!("../migrations/0012_plan.sql"),
    include_str!("../migrations/0013_turnover.sql"),
    include_str!("../migrations/0014_receipt_items.sql"),
];

/// The script after which expenses that are already closed return their
/// leftover budget.
const CLOSEOUT_SCRIPT: usize = 8;

/// Schema version this build understands (SQLite `user_version`).
pub const SCHEMA_VERSION: usize = MIGRATION_SCRIPTS.len();

pub fn migrations() -> Migrations<'static> {
    let steps = (1..).zip(MIGRATION_SCRIPTS).map(|(n, sql)| match n {
        CLOSEOUT_SCRIPT => M::up_with_hook(sql, |tx: &rusqlite::Transaction| {
            Ok(postings::close_out_past(tx)?)
        }),
        _ => M::up(sql),
    });
    Migrations::new(steps.collect())
}

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Migration(rusqlite_migration::Error),
    Ledger(ledger::LedgerError),
    Numbering(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sqlite(e) => write!(f, "database error: {e}"),
            Error::Migration(e) => write!(f, "migration error: {e}"),
            Error::Ledger(e) => write!(f, "{e}"),
            Error::Numbering(msg) => write!(f, "document numbering: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

impl From<rusqlite_migration::Error> for Error {
    fn from(e: rusqlite_migration::Error) -> Self {
        Error::Migration(e)
    }
}

impl From<ledger::LedgerError> for Error {
    fn from(e: ledger::LedgerError) -> Self {
        Error::Ledger(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Per-connection settings. Foreign keys are off by default in SQLite.
pub fn configure(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    Ok(())
}

/// Opens (or creates) the database file, runs pending migrations, and refuses
/// a database written by a newer OrgFin.
pub fn open(path: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    configure(&conn)?;
    migrations().to_latest(&mut conn)?;
    Ok(conn)
}

/// In-memory database at the latest schema, for tests.
pub fn open_in_memory() -> Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrations().to_latest(&mut conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        migrations().validate().unwrap();
    }

    #[test]
    fn schema_passes_integrity_and_fk_checks() {
        let conn = open_in_memory().unwrap();
        let ok: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ok, "ok");
        let fk_errors: i64 = conn
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(fk_errors, 0);
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v as usize, SCHEMA_VERSION);
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = std::env::temp_dir().join(format!("orgfin-newer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite");
        {
            let conn = open(&path).unwrap();
            conn.pragma_update(None, "user_version", (SCHEMA_VERSION + 1) as i64)
                .unwrap();
        }
        assert!(
            open(&path).is_err(),
            "an older build must not open a newer schema"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
