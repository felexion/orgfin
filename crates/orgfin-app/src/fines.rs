// SPDX-License-Identifier: GPL-3.0-or-later
//! Events and fines: who signed in and out, what each miss costs, and paying
//! or waiving it.
//!
//! The sheet has three kinds of cell, like the paper one: 0 for someone who
//! was there, the fine for a miss, and blank for nothing recorded. A blank
//! never costs anything.

use std::collections::HashMap;

use orgfin_db::postings::{self, Collection, Pay};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::booklets::suggest_anywhere;
use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, term_label, total,
    Res,
};
use crate::enrollment::{full_name, receipt_rows, running, ReceiptRow};
use crate::text::php;

// ---------------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: i64,
    pub name: String,
    pub date: String,
    /// The fine for one missed sign-in or sign-out.
    pub rate: i64,
    /// Members with something recorded. The fine can't change after the first.
    pub recorded: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub fine_id: i64,
    pub event_id: i64,
    /// `None` is a blank cell.
    pub missed_in: Option<bool>,
    pub missed_out: Option<bool>,
    /// What the misses cost, 0 once waived.
    pub amount: i64,
    pub paid: i64,
    pub waived_reason: Option<String>,
    /// `open` or `paid` when it is on a promissory note. Paying the note pays
    /// the fine.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinesRow {
    pub member_id: i64,
    pub student_id: Option<String>,
    pub name: String,
    pub year_level: Option<String>,
    pub course: Option<String>,
    pub marks: Vec<Mark>,
    /// Every fine of the semester that is not waived.
    pub charged: i64,
    pub paid: i64,
}

/// Fines of closed semesters that are still owed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EarlierFines {
    pub events: Vec<Event>,
    /// Only members who owe one, and only the marks they owe.
    pub rows: Vec<FinesRow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinesSheet {
    /// By date, oldest first.
    pub events: Vec<Event>,
    pub rows: Vec<FinesRow>,
    /// Receipts that paid fines, newest first.
    pub receipts: Vec<ReceiptRow>,
    /// Follows the last fines receipt.
    pub next_receipt_no: Option<String>,
    pub earlier: EarlierFines,
}

fn list_events(conn: &Connection, semester: i64) -> Res<Vec<Event>> {
    let rows = conn
        .prepare(
            "SELECT e.id, e.name, e.held_on, e.rate_per_miss,
                    (SELECT COUNT(*) FROM fine f WHERE f.fine_event_id = e.id)
               FROM fine_event e WHERE e.semester_id = ?1 ORDER BY e.held_on, e.id",
        )?
        .query_map([semester], |r| {
            Ok(Event {
                id: r.get(0)?,
                name: r.get(1)?,
                date: r.get(2)?,
                rate: r.get(3)?,
                recorded: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Every member with their marks in the events of the semesters that `which`
/// picks, by `d.semester_id`.
fn member_rows(conn: &Connection, which: &str, semester: i64) -> Res<Vec<FinesRow>> {
    let mut marks: HashMap<i64, Vec<Mark>> = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT f.member_id, f.id, f.fine_event_id, f.missed_sign_in, f.missed_sign_out, d.amount,
                (SELECT COALESCE(SUM(p.amount), 0) FROM payment p WHERE p.fine_id = f.id), f.waived_reason,
                (SELECT n.status FROM promissory_note_fine pf JOIN promissory_note n ON n.id = pf.promissory_note_id
                  WHERE pf.fine_id = f.id AND n.status <> 'void')
           FROM fine f JOIN fine_due d ON d.fine_id = f.id
          WHERE {which} ORDER BY f.id"
    ))?;
    for row in stmt.query_map([semester], |r| {
        let (amount, note): (i64, Option<String>) = (r.get(5)?, r.get(8)?);
        Ok((
            r.get::<_, i64>(0)?,
            Mark {
                fine_id: r.get(1)?,
                event_id: r.get(2)?,
                missed_in: r.get(3)?,
                missed_out: r.get(4)?,
                amount,
                paid: if note.as_deref() == Some("paid") {
                    amount
                } else {
                    r.get(6)?
                },
                waived_reason: r.get(7)?,
                note,
            },
        ))
    })? {
        let (member, mark) = row?;
        marks.entry(member).or_default().push(mark);
    }
    let rows = conn
        .prepare(
            "SELECT id, student_id, last_name, first_name, middle_name, suffix, year_level,
                    (SELECT name FROM course WHERE id = course_id)
               FROM member
              WHERE anonymized_at IS NULL
              ORDER BY last_name COLLATE NOCASE, first_name COLLATE NOCASE, id",
        )?
        .query_map([], |r| {
            let (last, first): (String, String) = (r.get(2)?, r.get(3)?);
            let (middle, suffix): (Option<String>, Option<String>) = (r.get(4)?, r.get(5)?);
            let member_id = r.get(0)?;
            let marks = marks.remove(&member_id).unwrap_or_default();
            Ok(FinesRow {
                member_id,
                student_id: r.get(1)?,
                name: full_name(&last, &first, middle.as_deref(), suffix.as_deref()),
                year_level: r.get(6)?,
                course: r.get(7)?,
                charged: marks.iter().map(|m| m.amount).sum(),
                paid: marks.iter().map(|m| m.paid).sum(),
                marks,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// What is still owed from the semesters before this one. A fine on a
/// promissory note is paid through the note.
fn earlier(conn: &Connection, sem: i64) -> Res<EarlierFines> {
    let mut rows = member_rows(
        conn,
        "d.semester_id IN (SELECT id FROM semester WHERE status = 'closed'
                              AND starts_on < (SELECT starts_on FROM semester WHERE id = ?1))",
        sem,
    )?;
    for r in &mut rows {
        r.marks.retain(|m| m.amount > m.paid && m.note.is_none());
        r.charged = r.marks.iter().map(|m| m.amount).sum();
        r.paid = r.marks.iter().map(|m| m.paid).sum();
    }
    rows.retain(|r| !r.marks.is_empty());
    let events = conn
        .prepare(
            "SELECT e.id, e.name, e.held_on, e.rate_per_miss, s.term, y.label
               FROM fine_event e JOIN semester s ON s.id = e.semester_id
               JOIN academic_year y ON y.id = s.academic_year_id
              WHERE s.status = 'closed' ORDER BY e.held_on, e.id",
        )?
        .query_map([], |r| {
            Ok(Event {
                id: r.get(0)?,
                name: format!(
                    "{} ({}, AY {})",
                    r.get::<_, String>(1)?,
                    term_label(&r.get::<_, String>(4)?),
                    r.get::<_, String>(5)?
                ),
                date: r.get(2)?,
                rate: r.get(3)?,
                recorded: 0,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|e| {
            rows.iter()
                .any(|r| r.marks.iter().any(|m| m.event_id == e.id))
        })
        .collect();
    Ok(EarlierFines { events, rows })
}

pub fn sheet(conn: &Connection) -> Res<FinesSheet> {
    let sem = open_semester(conn)?;
    let rows = member_rows(conn, "d.semester_id = ?1", sem.id)?;
    let receipts = receipt_rows(
        conn,
        "c.semester_id = ?1 AND EXISTS (SELECT 1 FROM payment p
                                         WHERE p.entry_id = c.entry_id AND p.fine_id IS NOT NULL)",
        sem.id,
    )?;
    Ok(FinesSheet {
        events: list_events(conn, sem.id)?,
        rows,
        next_receipt_no: suggest_anywhere(
            conn,
            receipts
                .iter()
                .find(|r| r.status != "reversed")
                .map(|r| r.receipt_no.as_str()),
        )?,
        receipts,
        earlier: match crate::semesters::viewed(conn)? {
            // Those are collected in the current semester.
            Some(_) => EarlierFines {
                events: vec![],
                rows: vec![],
            },
            None => earlier(conn, sem.id)?,
        },
    })
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventInput {
    pub id: Option<i64>,
    pub name: String,
    pub date: String,
    pub rate: i64,
}

pub(crate) fn event_named(conn: &Connection, semester: i64, name: &str) -> Res<Option<i64>> {
    // Compared here, since SQLite's NOCASE knows only A to Z.
    let wanted = name.trim().to_lowercase();
    Ok(list_events(conn, semester)?
        .into_iter()
        .find(|e| e.name.to_lowercase() == wanted)
        .map(|e| e.id))
}

pub fn save_event(conn: &mut Connection, e: &EventInput) -> Res<i64> {
    let tx = conn.transaction()?;
    let id = write_event(&tx, e)?;
    tx.commit()?;
    Ok(id)
}

pub(crate) fn write_event(tx: &Transaction, e: &EventInput) -> Res<i64> {
    let name = required("The event's name", &e.name)?;
    parse_date("The date", &e.date)?;
    if e.rate <= 0 {
        return Err(rule("The fine must be more than zero."));
    }
    let sem = open_semester(tx)?;
    if event_named(tx, sem.id, &name)?.is_some_and(|other| Some(other) != e.id) {
        return Err(rule(format!("There is already an event called {name}.")));
    }
    let id = match e.id {
        Some(id) => {
            let old = find_event(tx, id)?;
            if old.rate != e.rate && old.recorded > 0 {
                return Err(rule(format!(
                    "Attendance is already recorded for {}, so its fine stays {}.",
                    old.name,
                    php(old.rate)
                )));
            }
            // A receipt can't be older than what it pays for.
            let paid: Option<String> = tx.query_row(
                "SELECT MIN(day) FROM (
                     SELECT c.receipt_date AS day FROM collection_receipt_audit c
                       JOIN payment p ON p.entry_id = c.entry_id JOIN fine f ON f.id = p.fine_id
                      WHERE f.fine_event_id = ?1 AND c.status <> 'reversed'
                     UNION ALL
                     SELECT n.issued_on FROM promissory_note n
                       JOIN promissory_note_fine pf ON pf.promissory_note_id = n.id JOIN fine f ON f.id = pf.fine_id
                      WHERE f.fine_event_id = ?1 AND n.status <> 'void')",
                [id],
                |r| r.get(0),
            )?;
            if let Some(paid) = paid {
                check_order("The event", &e.date, "Its first receipt or note", &paid)?;
            }
            tx.execute(
                "UPDATE fine_event SET name = ?1, held_on = ?2 WHERE id = ?3",
                params![name, e.date, id],
            )?;
            if old.rate != e.rate {
                tx.execute(
                    "UPDATE fine_event SET rate_per_miss = ?1 WHERE id = ?2",
                    params![e.rate, id],
                )?;
            }
            id
        }
        None => {
            tx.execute(
                "INSERT INTO fine_event (semester_id, name, held_on, rate_per_miss) VALUES (?1, ?2, ?3, ?4)",
                params![sem.id, name, e.date, e.rate],
            )?;
            tx.last_insert_rowid()
        }
    };
    audit(
        tx,
        "save_fine_event",
        "fine_event",
        Some(id),
        None,
        Some(serde_json::to_value(e)?),
    )?;
    Ok(id)
}

pub(crate) fn find_event(conn: &Connection, id: i64) -> Res<Event> {
    let sem = open_semester(conn)?;
    list_events(conn, sem.id)?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| rule("That event does not exist this semester."))
}

/// Deletes an event and its attendance. Refused once money was collected on
/// it, even if that was undone, because the journal still points at it.
pub fn delete_event(conn: &mut Connection, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    let event = find_event(&tx, id)?;
    let used: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM fine f WHERE f.fine_event_id = ?1
                          AND (EXISTS (SELECT 1 FROM payment p WHERE p.fine_id = f.id)
                            OR EXISTS (SELECT 1 FROM promissory_note_fine n WHERE n.fine_id = f.id)))",
        [id],
        |r| r.get(0),
    )?;
    if used {
        return Err(rule(format!(
            "A fine from {} was already collected or promised, so the event stays on record.",
            event.name
        )));
    }
    tx.execute("DELETE FROM fine WHERE fine_event_id = ?1", [id])?;
    tx.execute("DELETE FROM fine_event WHERE id = ?1", [id])?;
    audit(
        &tx,
        "delete_fine_event",
        "fine_event",
        Some(id),
        Some(serde_json::to_value(&event)?),
        None,
    )?;
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Attendance
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkInput {
    pub member_id: i64,
    /// `None` clears the cell.
    pub missed_in: Option<bool>,
    pub missed_out: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Put {
    Same,
    Written,
    /// Left as it was, and why.
    Kept(&'static str),
}

/// Writes one member's cells for one event.
pub(crate) fn put_mark(tx: &Transaction, event: i64, m: &MarkInput) -> Res<Put> {
    let old = tx
        .query_row(
            "SELECT id, missed_sign_in, missed_sign_out, waived_reason IS NOT NULL,
                    (SELECT COALESCE(SUM(amount), 0) FROM payment WHERE fine_id = fine.id),
                    EXISTS (SELECT 1 FROM payment WHERE fine_id = fine.id),
                    (SELECT MAX(n.status <> 'void') FROM promissory_note_fine pf
                       JOIN promissory_note n ON n.id = pf.promissory_note_id WHERE pf.fine_id = fine.id)
               FROM fine WHERE fine_event_id = ?1 AND member_id = ?2",
            params![event, m.member_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    (r.get(1)?, r.get(2)?),
                    r.get::<_, bool>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, bool>(5)?,
                    r.get::<_, Option<bool>>(6)?,
                ))
            },
        )
        .optional()?;
    let new = (m.missed_in, m.missed_out);
    let blank = new == (None, None);
    let Some((id, was, waived, paid, receipts, noted)) = old else {
        if blank {
            return Ok(Put::Same);
        }
        tx.execute(
            "INSERT INTO fine (fine_event_id, member_id, missed_sign_in, missed_sign_out)
             VALUES (?1, ?2, ?3, ?4)",
            params![event, m.member_id, new.0, new.1],
        )?;
        return Ok(Put::Written);
    };
    if was == new {
        return Ok(Put::Same);
    }
    if paid != 0 {
        return Ok(Put::Kept("already paid"));
    }
    if noted == Some(true) {
        return Ok(Put::Kept("on a promissory note"));
    }
    if waived {
        return Ok(Put::Kept("waived"));
    }
    if blank {
        if receipts {
            return Ok(Put::Kept("on a receipt that was undone"));
        }
        if noted.is_some() {
            return Ok(Put::Kept("on a promissory note that was voided"));
        }
        tx.execute("DELETE FROM fine WHERE id = ?1", [id])?;
    } else {
        tx.execute(
            "UPDATE fine SET missed_sign_in = ?1, missed_sign_out = ?2 WHERE id = ?3",
            params![new.0, new.1, id],
        )?;
    }
    Ok(Put::Written)
}

/// Records who signed in and out. Only the members given change, and all of
/// them or none. Returns how many did.
pub fn save_attendance(conn: &mut Connection, event: i64, marks: &[MarkInput]) -> Res<usize> {
    let tx = conn.transaction()?;
    let e = find_event(&tx, event)?;
    let mut changed = Vec::new();
    for m in marks {
        let name = member_name(&tx, m.member_id)?;
        match put_mark(&tx, event, m)? {
            Put::Same => {}
            Put::Written => changed.push(m),
            Put::Kept(why) => {
                return Err(rule(format!(
                    "{name}'s fine for {} is {why}, so it can't change. Nothing was saved.",
                    e.name
                )))
            }
        }
    }
    if !changed.is_empty() {
        audit(
            &tx,
            "save_attendance",
            "fine_event",
            Some(event),
            None,
            Some(serde_json::to_value(&changed)?),
        )?;
    }
    let n = changed.len();
    tx.commit()?;
    Ok(n)
}

pub(crate) fn member_name(conn: &Connection, id: i64) -> Res<String> {
    conn.query_row(
        "SELECT last_name, first_name, middle_name, suffix FROM member
          WHERE id = ?1 AND anonymized_at IS NULL",
        [id],
        |r| {
            let (last, first): (String, String) = (r.get(0)?, r.get(1)?);
            let (middle, suffix): (Option<String>, Option<String>) = (r.get(2)?, r.get(3)?);
            Ok(full_name(
                &last,
                &first,
                middle.as_deref(),
                suffix.as_deref(),
            ))
        },
    )
    .optional()?
    .ok_or_else(|| rule("That member does not exist."))
}

// ---------------------------------------------------------------------------
// Collecting and waiving
// ---------------------------------------------------------------------------

pub(crate) struct Owed {
    pub(crate) member: i64,
    pub(crate) event: String,
    pub(crate) date: String,
    pub(crate) amount: i64,
    waived: bool,
    noted: bool,
}

/// The chosen fines, checked to be one member's and each named once.
fn chosen(conn: &Connection, fines: &[i64]) -> Res<Vec<Owed>> {
    if fines.is_empty() {
        return Err(rule("Choose at least one fine."));
    }
    let mut stmt = conn.prepare(
        "SELECT f.member_id, e.name, e.held_on,
                d.amount - (SELECT COALESCE(SUM(p.amount), 0) FROM payment p WHERE p.fine_id = f.id),
                f.waived_reason IS NOT NULL,
                EXISTS (SELECT 1 FROM promissory_note_fine pf JOIN promissory_note n ON n.id = pf.promissory_note_id
                         WHERE pf.fine_id = f.id AND n.status <> 'void')
           FROM fine f JOIN fine_event e ON e.id = f.fine_event_id JOIN fine_due d ON d.fine_id = f.id
          WHERE f.id = ?1",
    )?;
    let mut out: Vec<Owed> = Vec::with_capacity(fines.len());
    for (i, id) in fines.iter().enumerate() {
        let o = stmt
            .query_row([id], |r| {
                Ok(Owed {
                    member: r.get(0)?,
                    event: r.get(1)?,
                    date: r.get(2)?,
                    amount: r.get(3)?,
                    waived: r.get(4)?,
                    noted: r.get(5)?,
                })
            })
            .optional()?
            .ok_or_else(|| rule("That fine does not exist."))?;
        if fines[..i].contains(id) || out.first().is_some_and(|f| f.member != o.member) {
            return Err(rule("Choose the fines of one member, each of them once."));
        }
        out.push(o);
    }
    Ok(out)
}

/// The chosen fines, all still owed and not on a promissory note.
pub(crate) fn owed(conn: &Connection, fines: &[i64]) -> Res<Vec<Owed>> {
    let list = chosen(conn, fines)?;
    if let Some(o) = list.iter().find(|o| o.noted) {
        return Err(rule(format!(
            "The fine for {} is on a promissory note. Pay or void the note instead.",
            o.event
        )));
    }
    if let Some(o) = list.iter().find(|o| o.amount <= 0) {
        return Err(rule(format!(
            "Nothing is owed for {}. It is {}.",
            o.event,
            if o.waived {
                "waived"
            } else {
                "paid, or nothing was missed"
            }
        )));
    }
    Ok(list)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinesPayment {
    /// Fines of one member. Each is paid in full.
    pub fines: Vec<i64>,
    /// What was received, checked against the fines.
    pub amount: i64,
    pub receipt_no: String,
    pub date: String,
    pub received_by: Option<String>,
    /// The running session whose cash box the money went into.
    #[serde(default)]
    pub session_id: Option<i64>,
}

/// Records fines paid with one booklet receipt. The cash goes to Cash on Hand
/// and the Fines Fund.
pub fn collect(conn: &mut Connection, input: &FinesPayment) -> Res<i64> {
    let receipt_no = required("The receipt number", &input.receipt_no)?;
    parse_date("The date", &input.date)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let list = owed(&tx, &input.fines)?;
    for o in &list {
        check_order("The event", &o.date, "The date", &input.date)?;
    }
    let due = total(list.iter().map(|o| o.amount))?;
    if due != input.amount {
        return Err(rule(format!(
            "These fines come to {}, not {}.",
            php(due),
            php(input.amount)
        )));
    }
    if let Some(s) = input.session_id {
        running(&tx, s, &input.date)?;
    }
    let member = list[0].member;
    let category = tx
        .query_row(
            "SELECT id FROM income_category WHERE code = 'FINES'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let entry = postings::record_collection(
        &tx,
        &Collection {
            semester_id: sem.id,
            date: &input.date,
            receipt_no: &receipt_no,
            payer_member_id: Some(member),
            payer_name: &member_name(&tx, member)?,
            received_by: clean(&input.received_by).as_deref(),
            session_id: input.session_id,
            category_id: category,
            items: input.fines.iter().map(|&f| Pay::Fine(f)).collect(),
        },
        &now(),
    )?;
    audit(
        &tx,
        "collect_fines",
        "journal_entry",
        Some(entry),
        None,
        Some(serde_json::to_value(input)?),
    )?;
    tx.commit()?;
    Ok(entry)
}

/// Undoes a fines receipt. The fines are owed again.
pub fn undo(conn: &mut Connection, entry: i64, date: &str, reason: &str, by: &str) -> Res<i64> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let (paid_on, status): (String, String) = tx
        .query_row(
            "SELECT receipt_date, status FROM collection_receipt_audit c
              WHERE entry_id = ?1 AND EXISTS (SELECT 1 FROM payment p
                                               WHERE p.entry_id = c.entry_id AND p.fine_id IS NOT NULL)",
            [entry],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That is not a receipt for fines."))?;
    if status == "reversed" {
        return Err(rule("That receipt was already undone."));
    }
    check_order("The receipt", &paid_on, "The date", date)?;
    let id = postings::reverse_entry(&tx, entry, date, &reason, &by, &now())?;
    audit(
        &tx,
        "undo_fines",
        "journal_entry",
        Some(entry),
        None,
        Some(json!({ "reversal": id, "reason": reason, "recordedBy": by })),
    )?;
    tx.commit()?;
    Ok(id)
}

/// Lets a member off fines that are not paid. The misses stay on the sheet.
pub fn waive(conn: &mut Connection, fines: &[i64], date: &str, reason: &str) -> Res<()> {
    let reason = required("A reason", reason)?;
    parse_date("The date", date)?;
    let tx = conn.transaction()?;
    for (o, id) in owed(&tx, fines)?.iter().zip(fines) {
        check_order("The event", &o.date, "The date", date)?;
        tx.execute(
            "UPDATE fine SET waived_reason = ?1, waived_on = ?2 WHERE id = ?3",
            params![reason, date, id],
        )?;
        audit(
            &tx,
            "waive_fine",
            "fine",
            Some(*id),
            None,
            Some(json!({ "amount": o.amount, "date": date, "reason": reason })),
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Takes back waivers. The fines are owed again.
pub fn unwaive(conn: &mut Connection, fines: &[i64]) -> Res<()> {
    let tx = conn.transaction()?;
    for (o, id) in chosen(&tx, fines)?.iter().zip(fines) {
        if !o.waived {
            return Err(rule(format!("The fine for {} is not waived.", o.event)));
        }
        let before: (String, Option<String>) = tx.query_row(
            "SELECT waived_reason, waived_on FROM fine WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        tx.execute(
            "UPDATE fine SET waived_reason = NULL, waived_on = NULL WHERE id = ?1",
            [id],
        )?;
        audit(
            &tx,
            "unwaive_fine",
            "fine",
            Some(*id),
            Some(json!({ "reason": before.0, "date": before.1 })),
            None,
        )?;
    }
    tx.commit()?;
    Ok(())
}
