// SPDX-License-Identifier: GPL-3.0-or-later
//! Receipt booklets: which numbers each one holds, which were used, and when
//! to get another.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::common::{audit, check_order, now, parse_date, rule, Res};
use crate::enrollment::{following, number_ranges};

/// With this many receipts left in all, OrgFin reminds the treasurer.
const FEW: i64 = 10;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Booklet {
    pub id: i64,
    pub first_no: String,
    pub last_no: String,
    pub started_on: String,
    pub finished_on: Option<String>,
    /// Numbers recorded, spoiled ones included.
    pub used: i64,
    pub spoiled: i64,
    /// Skipped numbers, such as `105` or `107 to 109`.
    pub gaps: Vec<String>,
    /// `None` when the last page is used.
    pub next_no: Option<String>,
    /// Pages after the last one used.
    pub left: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loose {
    pub receipt_no: String,
    pub date: String,
    pub payer: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Booklets {
    /// Newest first.
    pub booklets: Vec<Booklet>,
    pub next_no: Option<String>,
    /// Receipts left in the booklets still in use.
    pub left: i64,
    pub few: bool,
    /// Receipts whose number is in no booklet, newest first.
    pub loose: Vec<Loose>,
}

fn list(conn: &Connection) -> Res<Vec<Booklet>> {
    let mut rows: Vec<(Booklet, i64, i64)> = conn
        .prepare(
            "SELECT id, first_no, last_no, started_on, finished_on, first_serial, last_serial
               FROM receipt_booklet ORDER BY started_on DESC, id DESC",
        )?
        .query_map([], |r| {
            Ok((
                Booklet {
                    id: r.get(0)?,
                    first_no: r.get(1)?,
                    last_no: r.get(2)?,
                    started_on: r.get(3)?,
                    finished_on: r.get(4)?,
                    used: 0,
                    spoiled: 0,
                    gaps: Vec::new(),
                    next_no: None,
                    left: 0,
                },
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let mut numbers = conn.prepare(
        "SELECT serial, MIN(status = 'void') FROM collection_receipt_audit
          WHERE status <> 'reversed' AND serial BETWEEN ?1 AND ?2
            AND receipt_date >= ?3 AND (?4 IS NULL OR receipt_date <= ?4)
          GROUP BY serial ORDER BY serial",
    )?;
    for (b, first, last) in &mut rows {
        let used: Vec<(i64, bool)> = numbers
            .query_map(params![*first, *last, b.started_on, b.finished_on], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<Result<_, _>>()?;
        let serials: Vec<i64> = used.iter().map(|u| u.0).collect();
        let highest = serials.last().copied().unwrap_or(*first - 1);
        let width = b.first_no.len();
        b.used = serials.len() as i64;
        b.spoiled = used.iter().filter(|u| u.1).count() as i64;
        b.gaps = number_ranges(&serials, *first, width);
        b.left = *last - highest;
        b.next_no = (b.left > 0).then(|| format!("{:0width$}", highest + 1));
    }
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// Whether a number belongs to a booklet that is still in use.
fn holds(b: &Booklet, receipt_no: &str) -> bool {
    let n = |s: &str| s.parse::<i64>().ok();
    b.finished_on.is_none()
        && receipt_no.bytes().all(|c| c.is_ascii_digit())
        && match (n(&b.first_no), n(receipt_no), n(&b.last_no)) {
            (Some(first), Some(x), Some(last)) => (first..=last).contains(&x),
            _ => false,
        }
}

/// After `last`: the rest of its booklet, then the one already begun, then the
/// oldest one that is not.
fn next_in(booklets: &[Booklet], last: Option<&str>) -> Option<String> {
    let open = || {
        booklets
            .iter()
            .rev()
            .filter(|b| b.finished_on.is_none() && b.next_no.is_some())
    };
    last.and_then(|last| open().find(|b| holds(b, last)))
        .or_else(|| open().find(|b| b.used > 0))
        .or_else(|| open().next())
        .and_then(|b| b.next_no.clone())
}

fn latest(conn: &Connection) -> Res<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT receipt_no FROM collection_receipt_audit WHERE status <> 'reversed'
              ORDER BY receipt_id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

/// The receipt number to offer. `last` is the one used before it. Without any
/// booklet on record it is the number that follows.
pub(crate) fn suggest(conn: &Connection, last: Option<&str>) -> Res<Option<String>> {
    let booklets = list(conn)?;
    if booklets.is_empty() {
        return Ok(last.and_then(following));
    }
    // Any receipt since then moved the booklet on.
    let latest = latest(conn)?;
    Ok(next_in(&booklets, last.or(latest.as_deref())))
}

/// The number to offer outside an enrollment session, where every kind of
/// payment shares the booklets.
pub(crate) fn suggest_anywhere(conn: &Connection, last: Option<&str>) -> Res<Option<String>> {
    let booklets = list(conn)?;
    if booklets.is_empty() {
        return Ok(last.and_then(following));
    }
    Ok(next_in(&booklets, latest(conn)?.as_deref()))
}

pub fn booklets(conn: &Connection) -> Res<Booklets> {
    let booklets = list(conn)?;
    let left = left(&booklets);
    let loose = conn
        .prepare(
            "SELECT receipt_no, receipt_date, payer_name FROM collection_receipt_audit a
              WHERE status <> 'reversed' AND NOT EXISTS (
                    SELECT 1 FROM receipt_booklet b
                     WHERE a.serial BETWEEN b.first_serial AND b.last_serial
                       AND a.receipt_date >= b.started_on
                       AND (b.finished_on IS NULL OR a.receipt_date <= b.finished_on))
              ORDER BY receipt_id DESC",
        )?
        .query_map([], |r| {
            Ok(Loose {
                receipt_no: r.get(0)?,
                date: r.get(1)?,
                payer: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Booklets {
        next_no: next_in(&booklets, latest(conn)?.as_deref()),
        left,
        few: !booklets.is_empty() && left <= FEW,
        booklets,
        loose,
    })
}

fn left(booklets: &[Booklet]) -> i64 {
    booklets
        .iter()
        .filter(|b| b.finished_on.is_none())
        .map(|b| b.left)
        .sum()
}

/// What the Overview says when the booklets are nearly used up.
pub(crate) fn reminder(conn: &Connection) -> Res<Option<String>> {
    let booklets = list(conn)?;
    let left = left(&booklets);
    Ok((!booklets.is_empty() && left <= FEW).then(|| match left {
        0 => "The receipt booklets are used up. Get another one.".to_owned(),
        1 => "The receipt booklets have 1 receipt left. Get another one.".to_owned(),
        n => format!("The receipt booklets have {n} receipts left. Get another one."),
    }))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookletInput {
    /// `None` for a new one.
    pub id: Option<i64>,
    pub first_no: String,
    pub last_no: String,
    pub started_on: String,
}

pub fn save(conn: &mut Connection, input: &BookletInput) -> Res<i64> {
    parse_date("The first day of use", &input.started_on)?;
    let (first, last) = (input.first_no.trim(), input.last_no.trim());
    let number = |s: &str| {
        (!s.is_empty() && s.len() <= 15 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i64>().ok())
            .flatten()
            .ok_or_else(|| rule("Type the numbers as printed, with digits only."))
    };
    let (a, b) = (number(first)?, number(last)?);
    if a > b {
        return Err(rule("The last number can't be before the first."));
    }
    if b - a >= 10_000 {
        return Err(rule(
            "That is more than 10,000 receipts. Check the two numbers.",
        ));
    }
    let tx = conn.transaction()?;
    crate::common::open_semester(&tx)?;
    let finished: Option<String> = match input.id {
        Some(id) => tx
            .query_row(
                "SELECT finished_on FROM receipt_booklet WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| rule("That booklet does not exist."))?,
        None => None,
    };
    if let Some(end) = &finished {
        check_order("The first day of use", &input.started_on, "The last", end)?;
    }
    overlap(&tx, input.id, a, b, &input.started_on, finished.as_deref())?;
    let id = match input.id {
        Some(id) => {
            tx.execute(
                "UPDATE receipt_booklet SET first_no = ?1, last_no = ?2, started_on = ?3 WHERE id = ?4",
                params![first, last, input.started_on, id],
            )?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO receipt_booklet (first_no, last_no, started_on, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![first, last, input.started_on, now()],
            )?;
            tx.last_insert_rowid()
        }
    };
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "save_booklet",
        "receipt_booklet",
        Some(id),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

/// Two booklets in use on the same day can't share a number.
fn overlap(
    conn: &Connection,
    id: Option<i64>,
    first: i64,
    last: i64,
    from: &str,
    to: Option<&str>,
) -> Res<()> {
    let other: Option<(String, String)> = conn
        .query_row(
            "SELECT first_no, last_no FROM receipt_booklet
              WHERE id IS NOT ?1 AND first_serial <= ?3 AND last_serial >= ?2
                AND (?5 IS NULL OR started_on <= ?5) AND (finished_on IS NULL OR finished_on >= ?4)",
            params![id, first, last, from, to],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match other {
        Some((a, b)) => Err(rule(format!(
            "Some of these numbers are in the booklet {a} to {b}, which is in use at the same time. Put that one away first."
        ))),
        None => Ok(()),
    }
}

/// Puts a booklet away on a day, or takes it out again.
pub fn put_away(conn: &mut Connection, id: i64, on: Option<&str>) -> Res<()> {
    let tx = conn.transaction()?;
    crate::common::open_semester(&tx)?;
    let (started, first, last): (String, i64, i64) = tx
        .query_row(
            "SELECT started_on, first_serial, last_serial FROM receipt_booklet WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That booklet does not exist."))?;
    if let Some(day) = on {
        check_order("The first day of use", &started, "The date", day)?;
        let later: Option<String> = tx.query_row(
            "SELECT MAX(receipt_date) FROM collection_receipt_audit
              WHERE status <> 'reversed' AND serial BETWEEN ?1 AND ?2 AND receipt_date > ?3",
            params![first, last, day],
            |r| r.get(0),
        )?;
        if let Some(later) = later {
            return Err(rule(format!(
                "A receipt of this booklet is dated {}, after that day.",
                crate::text::long_date(&later)
            )));
        }
    }
    overlap(&tx, Some(id), first, last, &started, on)?;
    tx.execute(
        "UPDATE receipt_booklet SET finished_on = ?1 WHERE id = ?2",
        params![on, id],
    )?;
    audit(
        &tx,
        "put_away_booklet",
        "receipt_booklet",
        Some(id),
        None,
        Some(serde_json::json!({ "on": on })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Takes a booklet off the list. Its receipts are not touched.
pub fn remove(conn: &mut Connection, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    if tx.execute("DELETE FROM receipt_booklet WHERE id = ?1", [id])? == 0 {
        return Err(rule("That booklet does not exist."));
    }
    audit(
        &tx,
        "remove_booklet",
        "receipt_booklet",
        Some(id),
        None,
        None,
    )?;
    tx.commit()?;
    Ok(())
}
