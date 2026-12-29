// SPDX-License-Identifier: GPL-3.0-or-later
//! Errors, validation and the audit log.

use std::fmt;

use orgfin_db::ledger::LedgerError;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::text::php;

/// `rule`: the request was refused and the message tells the treasurer why.
/// `internal`: something broke.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
}

pub type Res<T> = Result<T, AppError>;

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AppError {}

pub fn rule(message: impl Into<String>) -> AppError {
    AppError {
        code: "rule",
        message: message.into(),
    }
}

pub fn internal(message: impl fmt::Display) -> AppError {
    AppError {
        code: "internal",
        message: message.to_string(),
    }
}

/// Said when a change is tried while a closed semester is shown.
const CLOSED: &str = "A closed semester can be read and printed, but not changed. Go back to the current semester first.";

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        if let rusqlite::Error::SqliteFailure(code, Some(msg)) = &e {
            if code.code == rusqlite::ErrorCode::ReadOnly {
                return rule(CLOSED);
            }
            // Messages raised by the schema's own triggers are written for
            // people; built-in constraint messages are not.
            if code.code == rusqlite::ErrorCode::ConstraintViolation
                && !msg.contains("constraint failed")
            {
                return rule(msg.clone());
            }
        }
        internal(format!("database error: {e}"))
    }
}

impl From<LedgerError> for AppError {
    fn from(e: LedgerError) -> Self {
        match e {
            LedgerError::FundShort { fund, balance, .. } => {
                rule(format!("{fund} is short by {}.", php(-balance)))
            }
            LedgerError::LocationShort {
                location, balance, ..
            } => rule(format!("{location} is short by {}.", php(-balance))),
            LedgerError::SemesterNotOpen { .. } => rule(CLOSED),
            LedgerError::Sqlite(m) if m.contains("readonly database") => rule(CLOSED),
            LedgerError::Sqlite(m) => internal(format!("database error: {m}")),
            e @ (LedgerError::Misrouted { .. } | LedgerError::Unbalanced { .. }) => internal(e),
            e => rule(e.to_string()),
        }
    }
}

impl From<orgfin_db::Error> for AppError {
    fn from(e: orgfin_db::Error) -> Self {
        match e {
            orgfin_db::Error::Sqlite(e) => e.into(),
            orgfin_db::Error::Ledger(e) => e.into(),
            e => internal(e),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        internal(format!("file error: {e}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        internal(e)
    }
}

/// Current time as stored in `created_at` columns.
pub fn now() -> String {
    chrono::Utc::now()
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
        .replace("+00:00", "Z")
}

pub fn parse_date(what: &str, value: &str) -> Res<chrono::NaiveDate> {
    if value.len() == 10 {
        if let Ok(d) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
            return Ok(d);
        }
    }
    Err(rule(format!("{what} is not a valid date.")))
}

pub fn check_order(first_what: &str, first: &str, then_what: &str, then: &str) -> Res<()> {
    // ISO dates compare as text.
    if parse_date(then_what, then)? < parse_date(first_what, first)? {
        return Err(rule(format!(
            "{then_what} can't be before {} ({first}).",
            first_what.to_lowercase()
        )));
    }
    Ok(())
}

/// Trims, and turns an empty string into `None`.
pub fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn required(what: &str, value: &str) -> Res<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(rule(format!("{what} is required.")));
    }
    Ok(v.to_owned())
}

/// Adds signed amounts without wrapping.
pub fn total(amounts: impl IntoIterator<Item = i64>) -> Res<i64> {
    amounts
        .into_iter()
        .try_fold(0i64, i64::checked_add)
        .ok_or_else(|| rule("The amounts are too large."))
}

#[derive(Debug, Clone)]
pub struct Semester {
    pub id: i64,
    pub ay_id: i64,
    pub ay_code: String,
    pub ay_label: String,
}

/// The semester that everything is about: the open one, or a closed one while
/// it is shown. Then the connection refuses every change.
pub fn open_semester(conn: &Connection) -> Res<Semester> {
    let viewed = crate::semesters::viewed(conn)?;
    conn.query_row(
        "SELECT s.id, y.id, y.code, y.label FROM semester s JOIN academic_year y ON y.id = s.academic_year_id
          WHERE CASE WHEN ?1 IS NULL THEN s.status = 'open' ELSE s.id = ?1 END",
        [viewed],
        |r| {
            Ok(Semester {
                id: r.get(0)?,
                ay_id: r.get(1)?,
                ay_code: r.get(2)?,
                ay_label: r.get(3)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| rule("No semester is open."))
}

pub(crate) fn term_label(term: &str) -> &'static str {
    match term {
        "1" => "1st Semester",
        "2" => "2nd Semester",
        _ => "Summer",
    }
}

/// `1st Semester, AY 2026-2027`
pub fn semester_label(conn: &Connection, sem: &Semester) -> Res<String> {
    let term: String =
        conn.query_row("SELECT term FROM semester WHERE id = ?1", [sem.id], |r| {
            r.get(0)
        })?;
    Ok(format!("{}, AY {}", term_label(&term), sem.ay_label))
}

/// Records one action. Called inside the transaction that makes the change.
pub fn audit(
    conn: &Connection,
    action: &str,
    entity: &str,
    id: Option<i64>,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
) -> Res<()> {
    conn.execute(
        "INSERT INTO audit_log (at, action, entity, entity_id, before_json, after_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            now(),
            action,
            entity,
            id,
            before.map(|v| v.to_string()),
            after.map(|v| v.to_string())
        ],
    )?;
    Ok(())
}
