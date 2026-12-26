// SPDX-License-Identifier: GPL-3.0-or-later
//! Turning over to the next officers: the printed report, and what is left to
//! do before the books are really theirs. The money moves in
//! [`crate::semesters::close`], which ends the school year with it.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::booklets;
use crate::checks;
use crate::clearance;
use crate::common::{
    audit, clean, open_semester, parse_date, required, rule, semester_label, Res, Semester,
};
use crate::documents::{signatory, InCharge, Issued};
use crate::expenses::list_expenses;
use crate::notes::full_page;
use crate::render;
use crate::semesters::stage_label;
use crate::settings::Officer;
use crate::store::Store;
use crate::text::{long_date, php};

/// Refuses a roster without the one who takes over the money.
pub(crate) fn check_officers(officers: &[Officer]) -> Res<()> {
    let new = treasurer(officers).map_or("", |o| &o.full_name);
    required("The name of the new Treasurer", new).map(drop)
}

fn treasurer(officers: &[Officer]) -> Option<&Officer> {
    officers.iter().find(|o| o.role == "treasurer")
}

/// What is printed, as the books are before anything moves.
pub(crate) fn paper(
    conn: &Connection,
    sem: &Semester,
    officers: &[Officer],
    number: &str,
    date: &str,
) -> Res<Value> {
    let short: String = conn.query_row("SELECT short_code FROM org", [], |r| r.get(0))?;
    let roster = conn
        .prepare(
            "SELECT k.key, k.title, COALESCE(o.full_name, '') FROM officer_role k
               LEFT JOIN officer o ON o.role_key = k.key AND o.academic_year_id = ?1 ORDER BY k.sort_order",
        )?
        .query_map([sem.ay_id], |r| {
            let (key, title, old): (String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let new = officers
                .iter()
                .find(|o| o.role == key)
                .map_or("", |o| o.full_name.trim())
                .to_owned();
            Ok((title, old, new))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // The count made while closing, which is newer than any other.
    let counts: HashMap<i64, checks::Standing> = conn
        .prepare("SELECT location_id, counted, expected, note FROM semester_cash_count WHERE semester_id = ?1")?
        .query_map([sem.id], |r| {
            Ok((
                r.get(0)?,
                checks::Standing {
                    date: date.to_owned(),
                    found: r.get(1)?,
                    pending: 0,
                    expected: r.get(2)?,
                    note: r.get(3)?,
                },
            ))
        })?
        .collect::<Result<_, _>>()?;
    let places: Vec<Value> = checks::checks(conn)?
        .places
        .into_iter()
        .map(|mut p| {
            if let Some(c) = counts.get(&p.location_id) {
                p.checked = Some(c.clone());
            }
            json!({
                "name": p.name,
                "bank": p.kind == "bank",
                "books": php(p.balance),
                "found": p.checked.as_ref().map(|c| php(c.found)),
                "pending": p.checked.as_ref().filter(|c| c.pending != 0).map(|c| php(c.pending)),
                "date": p.checked.as_ref().map(|c| long_date(&c.date)),
                "difference": p.checked.as_ref().map(checks::Standing::difference).filter(|d| *d != 0)
                    .map(|d| format!("{} {}", php(d.abs()), if d < 0 { "short" } else { "over" })),
                "note": p.checked.and_then(|c| c.note),
            })
        })
        .collect();

    let funds: Vec<(String, i64)> = conn
        .prepare(
            "SELECT b.name, b.balance FROM fund_balance b JOIN fund f ON f.id = b.fund_id
              WHERE b.semester_id = ?1 AND b.balance <> 0 ORDER BY f.sort_order, f.id",
        )?
        .query_map([sem.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;

    let open: Vec<Value> = list_expenses(conn)?
        .into_iter()
        .filter(|x| x.stage != "closed" && x.stage != "cancelled")
        .filter(|x| x.kind != "supplemental" || x.released_on.is_none())
        .map(|x| {
            json!({
                "project": x.project,
                "number": x.dv_number,
                "amount": php(x.total),
                "stage": stage_label(&x.stage),
            })
        })
        .collect();

    // How many and how much. The names stay in the books.
    let debts = clearance::debts(conn)?;
    let owed: Vec<Value> = [
        ("note", "Promissory notes"),
        ("fine", "Fines without a note"),
        ("fee", "Membership fees without a note"),
    ]
    .into_iter()
    .map(|(kind, what)| {
        let list: Vec<_> = debts
            .values()
            .flatten()
            .filter(|d| d.kind == kind)
            .collect();
        let late = list
            .iter()
            .filter(|d| d.due_on.as_deref().is_some_and(|due| due < date))
            .count();
        json!({
            "what": what,
            "count": list.len(),
            "overdue": late,
            "amount": php(list.iter().map(|d| d.amount).sum()),
        })
    })
    .collect();
    let all_owed: i64 = debts.values().flatten().map(|d| d.amount).sum();

    let year_start: String = conn.query_row(
        "SELECT starts_on FROM academic_year WHERE id = ?1",
        [sem.ay_id],
        |r| r.get(0),
    )?;
    let booklets: Vec<Value> = booklets::booklets(conn)?
        .booklets
        .into_iter()
        // Those used up in earlier years were turned over before.
        .filter(|b| b.finished_on.as_ref().is_none_or(|d| *d >= year_start))
        .map(|b| {
            json!({
                "first": b.first_no,
                "last": b.last_no,
                "used": b.used,
                "spoiled": b.spoiled,
                "gaps": b.gaps,
                "next": b.next_no.filter(|_| b.finished_on.is_none()),
                "left": if b.finished_on.is_some() { 0 } else { b.left },
            })
        })
        .collect();

    let new = treasurer(officers);
    let none = InCharge::default();
    Ok(json!({
        "number": number,
        "draft": false,
        "date": long_date(date),
        "semester": semester_label(conn, sem)?,
        "officers": roster.into_iter().filter(|(_, old, new)| !old.is_empty() || !new.is_empty())
            .map(|(title, old, new)| json!({ "title": title, "old": old, "new": new })).collect::<Vec<_>>(),
        "places": places,
        "funds": funds.iter().map(|(name, amount)| json!({ "name": name, "amount": php(*amount) })).collect::<Vec<_>>(),
        "total": php(funds.iter().map(|f| f.1).sum()),
        "open": open,
        "owed": owed,
        "allOwed": php(all_owed),
        "booklets": booklets,
        "signatories": {
            "from": signatory(conn, "treasurer", &none.treasurer)?,
            "to": {
                "name": new.map_or("", |o| o.full_name.trim()),
                "title": new.and_then(|o| clean(&o.printed_title))
                    .unwrap_or_else(|| format!("{short} Treasurer")),
            },
            "certified": signatory(conn, "auditor", &none.auditor)?,
            "noted": signatory(conn, "adviser", &none.adviser)?,
        },
        "letterhead": full_page(conn)?,
    }))
}

/// The report as it would print today, marked as a draft. It takes no number,
/// and also lists the expenses that still have to be finished.
pub fn preview(conn: &Connection, store: &Store, officers: &[Officer], date: &str) -> Res<Vec<u8>> {
    parse_date("The date", date)?;
    let sem = open_semester(conn)?;
    let mut data = paper(conn, &sem, officers, "DRAFT", date)?;
    data["draft"] = json!(true);
    render::render(conn, store, "turnover", &data)
}

// ---------------------------------------------------------------------------
// Handing over
// ---------------------------------------------------------------------------

/// The last turnover, until another semester closes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Handover {
    pub report: Issued,
    pub date: String,
    /// The new Treasurer.
    pub to: String,
    /// What was done since the turnover.
    pub passphrase: bool,
    pub sign_in: bool,
    /// Saved with the passphrase that is used now.
    pub backup: bool,
    pub finished_on: Option<String>,
}

pub fn handover(conn: &Connection) -> Res<Option<Handover>> {
    let found = conn
        .query_row(
            "SELECT t.semester_id, t.document_id, d.number, c.closed_on, t.finished_on,
                    COALESCE((SELECT o.full_name FROM officer o JOIN semester s ON s.academic_year_id = o.academic_year_id
                               WHERE s.status = 'open' AND o.role_key = 'treasurer'), ''),
                    (SELECT MAX(id) FROM audit_log WHERE action = 'close_semester' AND entity_id = t.semester_id)
               FROM turnover t JOIN document d ON d.id = t.document_id
               JOIN semester_closing c ON c.semester_id = t.semester_id
              WHERE t.semester_id = (SELECT id FROM semester WHERE status = 'closed' ORDER BY starts_on DESC LIMIT 1)",
            [],
            |r| {
                Ok((
                    r.get::<_, Option<i64>>(6)?.unwrap_or_default(),
                    Handover {
                        report: Issued {
                            document_id: r.get(1)?,
                            number: r.get(2)?,
                        },
                        date: r.get(3)?,
                        finished_on: r.get(4)?,
                        to: r.get(5)?,
                        passphrase: false,
                        sign_in: false,
                        backup: false,
                    },
                ))
            },
        )
        .optional()?;
    let Some((closing, mut h)) = found else {
        return Ok(None);
    };
    let last = |action: &str, kind: Option<&str>| -> Res<Option<i64>> {
        Ok(conn.query_row(
            "SELECT MAX(id) FROM audit_log WHERE action = ?1 AND id > ?2
                AND (?3 IS NULL OR json_extract(after_json, '$.kind') = ?3)",
            params![action, closing, kind],
            |r| r.get(0),
        )?)
    };
    let passphrase = last(PASSPHRASE, None)?;
    h.passphrase = passphrase.is_some();
    h.sign_in = last(SIGN_IN, None)?.is_some();
    // Without a backup, `None` is less than any passphrase change.
    h.backup = last("backup", Some("manual"))?.is_some_and(|b| Some(b) > passphrase);
    Ok(Some(h))
}

/// Goes on record when the backup passphrase changes. The passphrase does not.
pub const PASSPHRASE: &str = "change_passphrase";
/// Goes on record when the username and password change.
pub const SIGN_IN: &str = "change_sign_in";

pub fn finish(conn: &mut Connection, date: &str) -> Res<()> {
    parse_date("The date", date)?;
    let tx = conn.transaction()?;
    let done = tx.execute(
        "UPDATE turnover SET finished_on = ?1 WHERE finished_on IS NULL
            AND semester_id = (SELECT id FROM semester WHERE status = 'closed' ORDER BY starts_on DESC LIMIT 1)",
        [date],
    )?;
    if done == 0 {
        return Err(rule("There is no turnover to finish."));
    }
    audit(
        &tx,
        "finish_turnover",
        "turnover",
        None,
        None,
        Some(json!({ "date": date })),
    )?;
    tx.commit()?;
    Ok(())
}
