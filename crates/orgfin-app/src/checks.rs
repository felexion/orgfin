// SPDX-License-Identifier: GPL-3.0-or-later
//! Checking the books against the real thing: a cash count on any day, a bank
//! account beside its passbook, and the interest and charges that only the
//! passbook shows.
//!
//! A check never changes the books. It keeps what was found, what the books
//! said, and why they differ.

use orgfin_db::postings;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{
    audit, clean, now, open_semester, parse_date, required, rule, total, Res, Semester,
};
use crate::text::{long_date, php};

/// Entries of the semester that is shown and of those before it.
pub(crate) const UP_TO: &str = "e.semester_id IN (SELECT id FROM semester
     WHERE starts_on <= (SELECT starts_on FROM semester WHERE id = ?1))";

/// What the books say a place holds at the end of a day.
fn books_on(conn: &Connection, sem: i64, location: i64, date: Option<&str>) -> Res<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(l.amount), 0) FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
              WHERE {UP_TO} AND l.location_id = ?2 AND (?3 IS NULL OR e.entry_date <= ?3)"
        ),
        params![sem, location, date],
        |r| r.get(0),
    )?)
}

/// A check that still holds: nothing moved in that place after it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub date: String,
    /// The counted cash or the passbook balance.
    pub found: i64,
    /// In the books and not in the passbook yet.
    pub pending: i64,
    pub expected: i64,
    pub note: Option<String>,
}

impl Standing {
    /// Over when above zero, short when below.
    pub fn difference(&self) -> i64 {
        self.found + self.pending - self.expected
    }
}

/// The last check of a place between two days, if it still holds on the
/// second. The count at a semester's closing is one too.
pub(crate) fn standing(
    conn: &Connection,
    sem: i64,
    location: i64,
    from: &str,
    to: &str,
) -> Res<Option<Standing>> {
    let row = |r: &rusqlite::Row| {
        Ok(Standing {
            date: r.get(0)?,
            found: r.get(1)?,
            pending: r.get(2)?,
            expected: r.get(3)?,
            note: r.get(4)?,
        })
    };
    let closing = conn
        .query_row(
            "SELECT s.closed_on, c.counted, 0, c.expected, c.note
               FROM semester_cash_count c JOIN semester_closing s ON s.semester_id = c.semester_id
              WHERE c.semester_id = ?1 AND c.location_id = ?2 AND s.closed_on BETWEEN ?3 AND ?4",
            params![sem, location, from, to],
            row,
        )
        .optional()?;
    if closing.is_some() {
        return Ok(closing);
    }
    Ok(conn
        .query_row(
            &format!(
                "SELECT c.checked_on, c.found, {PENDING}, c.expected, c.note FROM cash_check c
                  WHERE c.id = (SELECT id FROM cash_check
                                 WHERE semester_id = ?1 AND location_id = ?2 AND removed_at IS NULL
                                   AND checked_on BETWEEN ?3 AND ?4
                                 ORDER BY checked_on DESC, id DESC LIMIT 1)
                    AND NOT EXISTS (
                        SELECT 1 FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
                         WHERE {UP_TO} AND l.location_id = ?2 AND e.entry_date <= ?4
                           AND (e.id > c.last_entry_id OR e.entry_date > c.checked_on))"
            ),
            params![sem, location, from, to],
            row,
        )
        .optional()?)
}

const PENDING: &str = "(SELECT COALESCE(SUM(l.amount), 0) FROM cash_check_pending p
     JOIN journal_line l ON l.entry_id = p.entry_id AND l.location_id = c.location_id WHERE p.check_id = c.id)";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub location_id: i64,
    pub name: String,
    pub kind: String,
    pub balance: i64,
    /// `None` when it was not checked since its last entry.
    pub checked: Option<Standing>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: i64,
    pub place: String,
    pub kind: String,
    pub date: String,
    pub by: String,
    pub expected: i64,
    pub found: i64,
    pub pending: i64,
    pub difference: i64,
    pub note: Option<String>,
    /// By bill and coin, when it was counted that way.
    pub pieces: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    pub places: Vec<Place>,
    /// Newest first.
    pub checks: Vec<Check>,
}

/// Every place with money, and the semester's checks.
pub fn checks(conn: &Connection) -> Res<Checks> {
    let sem = open_semester(conn)?;
    let mut places: Vec<Place> = conn
        .prepare("SELECT id, name, kind, active FROM location ORDER BY sort_order, id")?
        .query_map([], |r| {
            let active: bool = r.get(3)?;
            Ok((
                Place {
                    location_id: r.get(0)?,
                    name: r.get(1)?,
                    kind: r.get(2)?,
                    balance: 0,
                    checked: None,
                },
                active,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|(mut p, active)| {
            p.balance = books_on(conn, sem.id, p.location_id, None)?;
            p.checked = standing(conn, sem.id, p.location_id, "0000-01-01", "9999-12-31")?;
            Ok((active || p.balance != 0).then_some(p))
        })
        .collect::<Res<Vec<Option<Place>>>>()?
        .into_iter()
        .flatten()
        .collect();
    places.sort_by_key(|p| p.kind != "bank");
    let mut checks: Vec<Check> = conn
        .prepare(&format!(
            "SELECT c.id, l.name, l.kind, c.checked_on, c.checked_by, c.expected, c.found, {PENDING}, c.note
               FROM cash_check c JOIN location l ON l.id = c.location_id
              WHERE c.semester_id = ?1 AND c.removed_at IS NULL ORDER BY c.checked_on DESC, c.id DESC"
        ))?
        .query_map([sem.id], |r| {
            let (expected, found, pending): (i64, i64, i64) = (r.get(5)?, r.get(6)?, r.get(7)?);
            Ok(Check {
                id: r.get(0)?,
                place: r.get(1)?,
                kind: r.get(2)?,
                date: r.get(3)?,
                by: r.get(4)?,
                expected,
                found,
                pending,
                difference: found + pending - expected,
                note: r.get(8)?,
                pieces: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut pieces = conn.prepare(
        "SELECT denomination, pieces FROM cash_check_piece WHERE check_id = ?1 ORDER BY denomination DESC",
    )?;
    for c in &mut checks {
        c.pieces = pieces
            .query_map([c.id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
    }
    Ok(Checks { places, checks })
}

// ---------------------------------------------------------------------------
// One check
// ---------------------------------------------------------------------------

/// An entry that moved money in a bank account since its last check.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankLine {
    pub entry_id: i64,
    pub date: String,
    pub kind: String,
    pub reference: Option<String>,
    pub project: Option<String>,
    pub amount: i64,
    /// The last check said the passbook did not show it yet.
    pub waiting: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    /// What the books say at the end of that day.
    pub expected: i64,
    pub last_check: Option<String>,
    /// Only for a bank account, newest first.
    pub lines: Vec<BankLine>,
}

fn kind_of(conn: &Connection, location: i64) -> Res<(String, String)> {
    conn.query_row(
        "SELECT kind, name FROM location WHERE id = ?1",
        [location],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| rule("That place does not exist."))
}

/// What to check a place against on a day.
pub fn sheet(conn: &Connection, location: i64, date: &str) -> Res<Sheet> {
    parse_date("The date", date)?;
    let sem = open_semester(conn)?;
    let (kind, _) = kind_of(conn, location)?;
    let last: Option<(i64, String, i64)> = conn
        .query_row(
            "SELECT id, checked_on, last_entry_id FROM cash_check
              WHERE location_id = ?1 AND removed_at IS NULL AND checked_on <= ?2
              ORDER BY checked_on DESC, id DESC LIMIT 1",
            params![location, date],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (last_id, last_on, last_entry) = match &last {
        Some((id, on, entry)) => (Some(*id), on.as_str(), *entry),
        None => (None, "", 0),
    };
    let mut lines: Vec<(BankLine, Option<i64>)> = if kind == "bank" {
        conn.prepare(&format!(
            "SELECT e.id, e.entry_date, COALESCE(a.type, e.kind), e.reference, p.name, SUM(l.amount),
                    w.entry_id IS NOT NULL, e.reverses_entry_id
               FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
               LEFT JOIN bank_adjustment a ON a.entry_id = e.id
               LEFT JOIN journal_entry_project j ON j.entry_id = e.id
               LEFT JOIN project p ON p.id = j.project_id
               LEFT JOIN cash_check_pending w ON w.entry_id = e.id AND w.check_id = ?4
              WHERE {UP_TO} AND l.location_id = ?2 AND e.entry_date <= ?3
                AND (e.id > ?6 OR e.entry_date > ?5 OR w.entry_id IS NOT NULL)
              GROUP BY e.id ORDER BY e.entry_date DESC, e.id DESC"
        ))?
        .query_map(
            params![sem.id, location, date, last_id, last_on, last_entry],
            |r| {
                Ok((
                    BankLine {
                        entry_id: r.get(0)?,
                        date: r.get(1)?,
                        kind: r.get(2)?,
                        reference: r.get(3)?,
                        project: r.get(4)?,
                        amount: r.get(5)?,
                        waiting: r.get(6)?,
                    },
                    r.get(7)?,
                ))
            },
        )?
        .collect::<Result<_, _>>()?
    } else {
        Vec::new()
    };
    // An entry and the one that undid it never reach the passbook.
    let undone: Vec<(i64, i64)> = lines
        .iter()
        .filter_map(|(l, reverses)| {
            let o = (*reverses)?;
            lines
                .iter()
                .any(|(x, _)| x.entry_id == o)
                .then_some((l.entry_id, o))
        })
        .collect();
    lines.retain(|(l, _)| {
        !undone
            .iter()
            .any(|(a, b)| l.entry_id == *a || l.entry_id == *b)
    });
    Ok(Sheet {
        expected: books_on(conn, sem.id, location, Some(date))?,
        last_check: last.map(|l| l.1),
        lines: lines.into_iter().map(|l| l.0).collect(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckInput {
    pub location_id: i64,
    pub date: String,
    /// The counted cash or the passbook balance.
    pub found: i64,
    pub by: String,
    /// Why it differs from the books.
    pub note: Option<String>,
    /// Bills and coins, when they were counted.
    pub pieces: Vec<(i64, i64)>,
    /// Entries that the passbook does not show yet.
    pub pending: Vec<i64>,
}

/// Bills and coins that add up to a total. Drops those with no pieces.
pub(crate) fn check_pieces(pieces: &[(i64, i64)], counted: i64) -> Res<Vec<(i64, i64)>> {
    if counted < 0 {
        return Err(rule("The counted cash can't be negative."));
    }
    let pieces: Vec<(i64, i64)> = pieces.iter().copied().filter(|p| p.1 != 0).collect();
    if pieces.iter().any(|(d, n)| *d <= 0 || *n < 0) {
        return Err(rule("The number of bills and coins can't be negative."));
    }
    if !pieces.is_empty() && total(pieces.iter().map(|(d, n)| d.saturating_mul(*n)))? != counted {
        return Err(rule(
            "The bills and coins don't add up to the counted cash.",
        ));
    }
    Ok(pieces)
}

/// Keeps a cash count or a passbook check.
pub fn save(conn: &mut Connection, input: &CheckInput) -> Res<i64> {
    let by = required("Who checked it", &input.by)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let (kind, place) = kind_of(&tx, input.location_id)?;
    let bank = kind == "bank";
    if bank && input.found < 0 {
        return Err(rule("The passbook balance can't be negative."));
    }
    if bank && !input.pieces.is_empty() {
        return Err(rule("A passbook has no bills and coins to count."));
    }
    let pieces = check_pieces(&input.pieces, input.found)?;
    let sheet = sheet(&tx, input.location_id, &input.date)?;
    let mut pending = input.pending.clone();
    pending.sort_unstable();
    pending.dedup();
    let waiting = total(
        pending
            .iter()
            .map(|id| {
                sheet
                    .lines
                    .iter()
                    .find(|l| l.entry_id == *id)
                    .map(|l| l.amount)
                    .ok_or_else(|| {
                        rule("An entry marked as not in the passbook yet is no longer in the list. Start the check again.")
                    })
            })
            .collect::<Res<Vec<_>>>()?,
    )?;
    let difference = input.found + waiting - sheet.expected;
    let note = clean(&input.note).filter(|_| difference != 0);
    if difference != 0 && note.is_none() {
        return Err(rule(format!(
            "{place} is {} by {} on {}. Say why, or what you will look into.",
            if difference > 0 { "over" } else { "short" },
            php(difference.abs()),
            long_date(&input.date)
        )));
    }
    tx.execute(
        "INSERT INTO cash_check (semester_id, location_id, checked_on, checked_by, expected, found,
                                 last_entry_id, note, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, (SELECT COALESCE(MAX(id), 0) FROM journal_entry), ?7, ?8)",
        params![
            sem.id,
            input.location_id,
            input.date,
            by,
            sheet.expected,
            input.found,
            note,
            now()
        ],
    )?;
    let id = tx.last_insert_rowid();
    for (denomination, n) in &pieces {
        tx.execute(
            "INSERT INTO cash_check_piece (check_id, denomination, pieces) VALUES (?1, ?2, ?3)",
            params![id, denomination, n],
        )?;
    }
    for entry in &pending {
        tx.execute(
            "INSERT INTO cash_check_pending (check_id, entry_id) VALUES (?1, ?2)",
            [id, *entry],
        )?;
    }
    let mut after = serde_json::to_value(input)?;
    after["expected"] = json!(sheet.expected);
    audit(&tx, "check_cash", "cash_check", Some(id), None, Some(after))?;
    tx.commit()?;
    Ok(id)
}

/// Takes back a check that was typed wrong. The row stays on record.
pub fn remove(conn: &mut Connection, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    let n = tx.execute(
        "UPDATE cash_check SET removed_at = ?1 WHERE id = ?2 AND removed_at IS NULL",
        params![now(), id],
    )?;
    if n == 0 {
        return Err(rule("That check does not exist."));
    }
    audit(&tx, "remove_check", "cash_check", Some(id), None, None)?;
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Interest and charges
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BankInput {
    pub location_id: i64,
    /// `interest`, `tax` or `charge`.
    pub kind: String,
    pub fund_id: i64,
    /// Always above zero. The kind says which way it goes.
    pub amount: i64,
    pub date: String,
    pub reference: Option<String>,
}

/// Records what the bank added or took by itself.
pub fn record_bank(conn: &mut Connection, input: &BankInput) -> Res<i64> {
    parse_date("The date", &input.date)?;
    if input.amount <= 0 {
        return Err(rule("Type an amount more than zero."));
    }
    let amount = match input.kind.as_str() {
        "interest" => input.amount,
        "tax" | "charge" => -input.amount,
        _ => return Err(rule("Choose interest, tax or a bank charge.")),
    };
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let id = post_bank(&tx, &sem, input, amount)?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "record_bank",
        "journal_entry",
        Some(id),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

fn post_bank(tx: &Transaction, sem: &Semester, input: &BankInput, amount: i64) -> Res<i64> {
    let id = postings::bank_adjustment(
        tx,
        sem.id,
        input.location_id,
        input.fund_id,
        amount,
        &input.date,
        clean(&input.reference).as_deref(),
        &now(),
    )?;
    tx.execute(
        "INSERT INTO bank_adjustment (entry_id, type) VALUES (?1, ?2)",
        params![id, input.kind],
    )?;
    Ok(id)
}
