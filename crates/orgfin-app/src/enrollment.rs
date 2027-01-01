// SPDX-License-Identifier: GPL-3.0-or-later
//! Enrollment Mode: the fee schedule, the member registry, and the sessions
//! at the payment table.
//!
//! Every payment is posted when it is recorded, never at the end of the
//! session. Ending a session compares the counted cash with what the books
//! expect and locks the session; it moves no money.

use std::collections::BTreeMap;

use orgfin_db::postings::{self, Collection, Pay};
use orgfin_db::rules;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::booklets::suggest;
use crate::checks::check_pieces;
use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, total, Res,
};
use crate::courses;
use crate::notes::{check_no_note_after, open_fee_note};
use crate::soc::save_count;
use crate::text::php;

/// Day 1 to 4 serve that year level; day 5 serves late and irregular students.
pub fn day_label(day: i64) -> &'static str {
    match day {
        1 => "Day 1: 1st years",
        2 => "Day 2: 2nd years",
        3 => "Day 3: 3rd years",
        4 => "Day 4: 4th years",
        5 => "Day 5: late and irregular",
        _ => "Enrollment session",
    }
}

pub fn year_label(level: Option<&str>) -> &'static str {
    match level {
        Some("1") => "1st year",
        Some("2") => "2nd year",
        Some("3") => "3rd year",
        Some("4") => "4th year",
        Some("irregular") => "Irregular",
        _ => "Not set",
    }
}

fn check_level(level: &str) -> Res<()> {
    if ["1", "2", "3", "4", "irregular"].contains(&level) {
        Ok(())
    } else {
        Err(rule("Choose the year level."))
    }
}

// ---------------------------------------------------------------------------
// Fee schedule
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeePart {
    pub fund_id: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeItem {
    /// Ignored when saving: the schedule is replaced as a whole.
    #[serde(default)]
    pub id: Option<i64>,
    pub name: String,
    pub optional: bool,
    pub parts: Vec<FeePart>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeSchedule {
    pub items: Vec<FeeItem>,
    /// A member was already charged, so the schedule can't change.
    pub locked: bool,
    /// Least part of the charge a first payment must cover, in basis points.
    pub minimum_bp: i64,
}

pub fn fee_schedule(conn: &Connection) -> Res<FeeSchedule> {
    let sem = open_semester(conn)?;
    let mut items: Vec<FeeItem> = conn
        .prepare(
            "SELECT id, name, optional FROM fee_item WHERE semester_id = ?1 ORDER BY sort_order, id",
        )?
        .query_map([sem.id], |r| {
            Ok(FeeItem {
                id: Some(r.get(0)?),
                name: r.get(1)?,
                optional: r.get(2)?,
                parts: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut parts = conn.prepare(
        "SELECT fund_id, amount FROM fee_part WHERE fee_item_id = ?1 ORDER BY sort_order, id",
    )?;
    for i in &mut items {
        i.parts = parts
            .query_map([i.id], |r| {
                Ok(FeePart {
                    fund_id: r.get(0)?,
                    amount: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
    }
    let minimum_bp = conn.query_row(
        "SELECT pn_min_payment_bp FROM semester WHERE id = ?1",
        [sem.id],
        |r| r.get(0),
    )?;
    Ok(FeeSchedule {
        items,
        locked: schedule_locked(conn, sem.id)?,
        minimum_bp,
    })
}

fn schedule_locked(conn: &Connection, semester: i64) -> Res<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM enrollment_charge c JOIN fee_item i ON i.id = c.fee_item_id
                         WHERE i.semester_id = ?1)",
        [semester],
        |r| r.get(0),
    )?)
}

/// Replaces the semester's fee schedule. Refused once a member is charged,
/// because payments are split by it.
pub fn save_fee_schedule(conn: &mut Connection, items: &[FeeItem]) -> Res<()> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    if schedule_locked(&tx, sem.id)? {
        return Err(rule(
            "Members are already charged by this fee schedule, so it can't change this semester.",
        ));
    }
    tx.execute(
        "DELETE FROM fee_part WHERE fee_item_id IN (SELECT id FROM fee_item WHERE semester_id = ?1)",
        [sem.id],
    )?;
    tx.execute("DELETE FROM fee_item WHERE semester_id = ?1", [sem.id])?;
    write_fees(&tx, sem.id, items)?;
    audit(
        &tx,
        "save_fee_schedule",
        "semester",
        Some(sem.id),
        None,
        Some(serde_json::to_value(items)?),
    )?;
    tx.commit()?;
    Ok(())
}

/// Writes the fees of a semester that has none yet.
pub(crate) fn write_fees(tx: &Transaction, semester: i64, items: &[FeeItem]) -> Res<()> {
    if !items.iter().any(|i| !i.optional) {
        return Err(rule("Add the fee that every member pays."));
    }
    for (i, item) in items.iter().enumerate() {
        let name = required("The fee's name", &item.name)?;
        if items[..i]
            .iter()
            .any(|o| o.name.trim().eq_ignore_ascii_case(&name))
        {
            return Err(rule(format!("{name} is listed twice.")));
        }
        if item.parts.is_empty() {
            return Err(rule(format!("Choose the funds that {name} goes to.")));
        }
        total(item.parts.iter().map(|p| p.amount))?;
        tx.execute(
            "INSERT INTO fee_item (semester_id, name, optional, sort_order) VALUES (?1, ?2, ?3, ?4)",
            params![semester, name, item.optional, i as i64],
        )?;
        let id = tx.last_insert_rowid();
        for (k, p) in item.parts.iter().enumerate() {
            if p.amount <= 0 {
                return Err(rule(format!(
                    "Every part of {name} must be more than zero."
                )));
            }
            if item.parts[..k].iter().any(|o| o.fund_id == p.fund_id) {
                return Err(rule(format!("{name} lists the same fund twice.")));
            }
            let (fund, restricted) = crate::resolutions::check_fund(tx, semester, p.fund_id)?;
            if restricted {
                return Err(rule(format!(
                    "{fund} is restricted, so fees can't be collected into it."
                )));
            }
            tx.execute(
                "INSERT INTO fee_part (fee_item_id, fund_id, amount, sort_order) VALUES (?1, ?2, ?3, ?4)",
                params![id, p.fund_id, p.amount, k as i64],
            )?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberInput {
    pub id: Option<i64>,
    pub student_id: String,
    pub last_name: String,
    pub first_name: String,
    pub middle_name: Option<String>,
    pub suffix: Option<String>,
    pub year_level: String,
    /// Filled in when the organization has only one course.
    pub course_id: Option<i64>,
    pub track_id: Option<i64>,
    /// What is left of a track typed before there was a list.
    pub old_track: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: i64,
    pub student_id: Option<String>,
    pub last_name: String,
    pub first_name: String,
    pub middle_name: Option<String>,
    pub suffix: Option<String>,
    pub year_level: Option<String>,
    pub course_id: Option<i64>,
    pub course: Option<String>,
    pub track_id: Option<i64>,
    pub track: Option<String>,
    /// A track typed by hand that is not on the list yet.
    pub old_track: Option<String>,
    /// `Cruz, Ana M. Jr.`
    pub name: String,
    /// This semester: charged and paid so far, when enrolled.
    pub charged: Option<i64>,
    pub paid: Option<i64>,
    /// Optional items on the charge.
    pub items: Vec<i64>,
    /// The unpaid promissory note on this semester's balance.
    pub note_id: Option<i64>,
}

/// `Cruz, Ana M. Jr.`
pub(crate) fn full_name(
    last: &str,
    first: &str,
    middle: Option<&str>,
    suffix: Option<&str>,
) -> String {
    let mut out = format!("{last}, {first}");
    if let Some(c) = middle.and_then(|m| m.trim().chars().next()) {
        out.push_str(&format!(" {}.", c.to_uppercase()));
    }
    if let Some(s) = suffix {
        out.push_str(&format!(" {s}"));
    }
    out
}

/// Creates or edits a member. The open semester's enrollment follows the
/// correction; earlier semesters keep the year level and course they were
/// recorded with.
pub fn save_member(conn: &mut Connection, m: &MemberInput) -> Res<i64> {
    let student_id = required("The student ID", &m.student_id)?;
    let last = required("The last name", &m.last_name)?;
    let first = required("The first name", &m.first_name)?;
    check_level(&m.year_level)?;
    let tx = conn.transaction()?;
    let removed: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM member WHERE id = ?1 AND anonymized_at IS NOT NULL)",
        [m.id],
        |r| r.get(0),
    )?;
    if removed {
        return Err(rule(
            "This member's details were removed, so they can't be edited.",
        ));
    }
    let taken: Option<String> = tx
        .query_row(
            "SELECT last_name || ', ' || first_name FROM member
              WHERE student_id = ?1 COLLATE NOCASE AND id IS NOT ?2",
            params![student_id, m.id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(name) = taken {
        return Err(rule(format!(
            "Student ID {student_id} already belongs to {name}."
        )));
    }
    let (middle, suffix) = (clean(&m.middle_name), clean(&m.suffix));
    let before = tx
        .query_row(
            "SELECT course_id, track_id FROM member WHERE id = ?1",
            [m.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_default();
    let (course, track) = courses::check(&tx, (m.course_id, m.track_id), before)?;
    let old_track = clean(&m.old_track).filter(|_| track.is_none());
    let id = match m.id {
        Some(id) => {
            let changed = tx.execute(
                "UPDATE member SET student_id = ?1, last_name = ?2, first_name = ?3, middle_name = ?4,
                        suffix = ?5, year_level = ?6, course_id = ?7, track_id = ?8, track = ?9 WHERE id = ?10",
                params![
                    student_id,
                    last,
                    first,
                    middle,
                    suffix,
                    m.year_level,
                    course,
                    track,
                    old_track,
                    id
                ],
            )?;
            if changed == 0 {
                return Err(rule("That member does not exist."));
            }
            tx.execute(
                "UPDATE enrollment SET year_level = ?1
                  WHERE member_id = ?2 AND semester_id IN (SELECT id FROM semester WHERE status = 'open')",
                params![m.year_level, id],
            )?;
            courses::follow(&tx, id)?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO member (student_id, last_name, first_name, middle_name, suffix, year_level,
                                     course_id, track_id, track, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    student_id,
                    last,
                    first,
                    middle,
                    suffix,
                    m.year_level,
                    course,
                    track,
                    old_track,
                    now()
                ],
            )?;
            tx.last_insert_rowid()
        }
    };
    // Which member, not their details: the log can never be trimmed.
    audit(&tx, "save_member", "member", Some(id), None, None)?;
    tx.commit()?;
    Ok(id)
}

/// Every member with where they stand this semester, by name.
pub fn list_members(conn: &Connection) -> Res<Vec<Member>> {
    let sem = open_semester(conn)?;
    let mut items: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT e.member_id, c.fee_item_id FROM enrollment e
           JOIN enrollment_charge c ON c.enrollment_id = e.id
           JOIN fee_item i ON i.id = c.fee_item_id AND i.optional = 1
          WHERE e.semester_id = ?1",
    )?;
    for row in stmt.query_map([sem.id], |r| Ok((r.get(0)?, r.get(1)?)))? {
        let (member, item): (i64, i64) = row?;
        items.entry(member).or_default().push(item);
    }
    let mut rows: Vec<Member> = conn
        .prepare(
            "SELECT m.id, m.student_id, m.last_name, m.first_name, m.middle_name, m.suffix, m.year_level,
                    b.charged, b.paid,
                    (SELECT n.id FROM promissory_note n WHERE n.enrollment_id = b.enrollment_id AND n.status = 'open'),
                    m.course_id, c.name, m.track_id, t.name, m.track
               FROM member m
               LEFT JOIN course c ON c.id = m.course_id
               LEFT JOIN track t ON t.id = m.track_id
               LEFT JOIN enrollment_balance b ON b.member_id = m.id AND b.semester_id = ?1
              WHERE m.anonymized_at IS NULL
              ORDER BY m.last_name COLLATE NOCASE, m.first_name COLLATE NOCASE, m.id",
        )?
        .query_map([sem.id], |r| {
            let (last, first): (String, String) = (r.get(2)?, r.get(3)?);
            let (middle, suffix): (Option<String>, Option<String>) = (r.get(4)?, r.get(5)?);
            Ok(Member {
                id: r.get(0)?,
                student_id: r.get(1)?,
                name: full_name(&last, &first, middle.as_deref(), suffix.as_deref()),
                last_name: last,
                first_name: first,
                middle_name: middle,
                suffix,
                year_level: r.get(6)?,
                charged: r.get(7)?,
                paid: r.get(8)?,
                items: Vec::new(),
                note_id: r.get(9)?,
                course_id: r.get(10)?,
                course: r.get(11)?,
                track_id: r.get(12)?,
                track: r.get(13)?,
                old_track: r.get(14)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    for m in &mut rows {
        m.items = items.remove(&m.id).unwrap_or_default();
    }
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInput {
    pub day: i64,
    pub date: String,
    pub first_receipt_no: String,
    /// Change already in the box. Not income, so it never reaches the books.
    pub opening_cash: i64,
    pub collectors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: i64,
    pub day: i64,
    pub label: String,
    pub date: String,
    /// `running`, `paused` or `ended`.
    pub state: &'static str,
    pub first_receipt_no: Option<String>,
    pub opening_cash: i64,
    /// What its receipts stand for now, corrections included.
    pub collected: i64,
    /// Starting cash plus collections. Frozen when the session ends.
    pub expected_cash: i64,
    pub counted_cash: Option<i64>,
    /// Members whose enrollment belongs to this session and who have paid.
    pub members: i64,
    /// How many of them have paid in full.
    pub paid_in_full: i64,
    pub collectors: Vec<String>,
    /// The Summary of Collection issued for it.
    pub soc_document_id: Option<i64>,
    pub soc_number: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptRow {
    pub entry_id: Option<i64>,
    pub receipt_no: String,
    pub date: String,
    pub payer: String,
    pub amount: i64,
    /// `active`, `reversed`, `replacement` or `void`.
    pub status: String,
    /// Another receipt record this semester has the same number.
    pub duplicate: bool,
    /// `fees`, `fines` or `note`. A spoiled receipt pays for nothing.
    pub pays: Option<String>,
}

/// Members of one course who have paid.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CourseCount {
    /// `None` for members who have no course yet.
    pub course: Option<String>,
    pub full: i64,
    pub partial: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetail {
    #[serde(flatten)]
    pub session: Session,
    /// In the order of the course list. Empty while no member has a course.
    pub courses: Vec<CourseCount>,
    /// Newest first.
    pub receipts: Vec<ReceiptRow>,
    /// Skipped booklet numbers, such as `105` or `107 to 109`.
    pub gaps: Vec<String>,
    /// Follows the highest receipt in use, keeping its leading zeros.
    pub next_receipt_no: Option<String>,
}

/// Money on a session's receipts that has not been reversed.
const COLLECTED: &str = "SELECT COALESCE(SUM(p.amount), 0) FROM collection_receipt c
     JOIN payment p ON p.entry_id = c.entry_id
    WHERE c.session_id = s.id
      AND NOT EXISTS (SELECT 1 FROM journal_entry r WHERE r.reverses_entry_id = c.entry_id)";

fn session_columns() -> String {
    format!(
        "SELECT s.id, COALESCE(s.day, 0), COALESCE(s.held_on, substr(s.opened_at, 1, 10)),
                CASE WHEN s.closed_at IS NOT NULL THEN 2 WHEN s.paused_at IS NOT NULL THEN 1 ELSE 0 END,
                s.first_receipt_no, s.opening_cash, ({COLLECTED}), s.expected_cash, s.counted_cash,
                (SELECT COUNT(*) FROM enrollment e JOIN enrollment_balance b ON b.enrollment_id = e.id
                  WHERE e.session_id = s.id AND b.paid > 0),
                (SELECT COUNT(*) FROM enrollment e JOIN enrollment_balance b ON b.enrollment_id = e.id
                  WHERE e.session_id = s.id AND b.paid > 0 AND b.paid >= b.charged),
                s.soc_document_id, (SELECT number FROM document WHERE id = s.soc_document_id)
           FROM enrollment_session s"
    )
}

fn read_session(r: &Row) -> rusqlite::Result<Session> {
    let day: i64 = r.get(1)?;
    let (opening, collected): (i64, i64) = (r.get(5)?, r.get(6)?);
    Ok(Session {
        id: r.get(0)?,
        day,
        label: day_label(day).to_owned(),
        date: r.get(2)?,
        state: ["running", "paused", "ended"][r.get::<_, i64>(3)?.clamp(0, 2) as usize],
        first_receipt_no: r.get(4)?,
        opening_cash: opening,
        collected,
        expected_cash: r.get::<_, Option<i64>>(7)?.unwrap_or(opening + collected),
        counted_cash: r.get(8)?,
        members: r.get(9)?,
        paid_in_full: r.get(10)?,
        collectors: Vec::new(),
        soc_document_id: r.get(11)?,
        soc_number: r.get(12)?,
    })
}

fn add_collectors(conn: &Connection, s: &mut Session) -> Res<()> {
    s.collectors = conn
        .prepare(
            "SELECT name FROM enrollment_session_collector WHERE session_id = ?1 ORDER BY position",
        )?
        .query_map([s.id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(())
}

/// Whether a session is running or paused, in any semester.
pub fn in_session(conn: &Connection) -> Res<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM enrollment_session WHERE closed_at IS NULL)",
        [],
        |r| r.get(0),
    )?)
}

/// The semester's sessions, newest first.
pub fn list_sessions(conn: &Connection) -> Res<Vec<Session>> {
    let sem = open_semester(conn)?;
    let mut rows: Vec<Session> = conn
        .prepare(&format!(
            "{} WHERE s.semester_id = ?1 ORDER BY s.id DESC",
            session_columns()
        ))?
        .query_map([sem.id], read_session)?
        .collect::<Result<_, _>>()?;
    for s in &mut rows {
        add_collectors(conn, s)?;
    }
    Ok(rows)
}

fn load_session(conn: &Connection, id: i64) -> Res<Session> {
    let mut s = conn
        .query_row(
            &format!("{} WHERE s.id = ?1", session_columns()),
            [id],
            read_session,
        )
        .optional()?
        .ok_or_else(|| rule("That enrollment session does not exist."))?;
    add_collectors(conn, &mut s)?;
    Ok(s)
}

/// Booklet receipts matching a condition on `c` with one id, newest first.
pub(crate) fn receipt_rows(
    conn: &Connection,
    condition: &'static str,
    id: i64,
) -> Res<Vec<ReceiptRow>> {
    let rows = conn
        .prepare(&format!(
            "SELECT c.entry_id, c.receipt_no, c.receipt_date, c.payer_name,
                    (SELECT COALESCE(SUM(p.amount), 0) FROM payment p WHERE p.entry_id = c.entry_id),
                    a.status,
                    a.status <> 'reversed' AND EXISTS (
                        SELECT 1 FROM collection_receipt_audit o
                         WHERE o.semester_id = c.semester_id AND o.receipt_no = c.receipt_no
                           AND o.receipt_id <> c.id AND o.status <> 'reversed'),
                    (SELECT CASE WHEN p.fine_id IS NOT NULL THEN 'fines'
                                 WHEN p.promissory_note_id IS NOT NULL THEN 'note' ELSE 'fees' END
                       FROM payment p WHERE p.entry_id = c.entry_id LIMIT 1)
               FROM collection_receipt c JOIN collection_receipt_audit a ON a.receipt_id = c.id
              WHERE {condition} ORDER BY c.id DESC"
        ))?
        .query_map([id], |r| {
            Ok(ReceiptRow {
                entry_id: r.get(0)?,
                receipt_no: r.get(1)?,
                date: r.get(2)?,
                payer: r.get(3)?,
                amount: r.get(4)?,
                status: r.get(5)?,
                duplicate: r.get(6)?,
                pays: r.get(7)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// A booklet receipt, and enough to open it where it was recorded.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundReceipt {
    pub id: i64,
    pub receipt_no: String,
    pub date: String,
    pub payer: String,
    pub session_id: Option<i64>,
    /// `fees`, `fines`, `note` or `income`. A spoiled receipt pays for nothing.
    pub pays: Option<String>,
}

/// Every receipt of the open semester, newest first, for the search.
pub fn find_receipts(conn: &Connection) -> Res<Vec<FoundReceipt>> {
    let sem = open_semester(conn)?;
    let rows = conn
        .prepare(
            "SELECT c.id, c.receipt_no, c.receipt_date, c.payer_name, c.session_id,
                    COALESCE((SELECT CASE WHEN p.fine_id IS NOT NULL THEN 'fines'
                                          WHEN p.promissory_note_id IS NOT NULL THEN 'note' ELSE 'fees' END
                                FROM payment p WHERE p.entry_id = c.entry_id LIMIT 1),
                             CASE WHEN c.entry_id IS NOT NULL THEN 'income' END)
               FROM collection_receipt c WHERE c.semester_id = ?1 ORDER BY c.id DESC",
        )?
        .query_map([sem.id], |r| {
            Ok(FoundReceipt {
                id: r.get(0)?,
                receipt_no: r.get(1)?,
                date: r.get(2)?,
                payer: r.get(3)?,
                session_id: r.get(4)?,
                pays: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get_session(conn: &Connection, id: i64) -> Res<SessionDetail> {
    let session = load_session(conn, id)?;
    let receipts = receipt_rows(conn, "c.session_id = ?1", id)?;
    // The highest number in use, since a skipped page may be recorded late. A
    // reversed one is left out: it may have been typed wrong.
    let mut live = receipts
        .iter()
        .filter(|r| r.status != "reversed")
        .peekable();
    let next_receipt_no = match live.peek() {
        Some(_) => {
            let highest = live
                .filter_map(|r| Some((r.receipt_no.parse::<i64>().ok()?, r.receipt_no.as_str())))
                .max()
                .map(|(_, no)| no);
            suggest(conn, highest)?
        }
        None => session.first_receipt_no.clone(),
    };
    let mut courses: Vec<CourseCount> = conn
        .prepare(
            "SELECT c.name, SUM(b.paid >= b.charged), SUM(b.paid < b.charged)
               FROM enrollment e JOIN enrollment_balance b ON b.enrollment_id = e.id
               LEFT JOIN course c ON c.id = e.course_id
              WHERE e.session_id = ?1 AND b.paid > 0
              GROUP BY e.course_id ORDER BY c.id IS NULL, c.sort_order, c.id",
        )?
        .query_map([id], |r| {
            Ok(CourseCount {
                course: r.get(0)?,
                full: r.get(1)?,
                partial: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    if courses.iter().all(|c| c.course.is_none()) {
        courses.clear();
    }
    Ok(SessionDetail {
        gaps: gaps(conn, &session)?,
        courses,
        session,
        receipts,
        next_receipt_no,
    })
}

/// `0099` to `0100`. `None` when the number isn't all digits.
pub(crate) fn following(receipt_no: &str) -> Option<String> {
    if receipt_no.is_empty() || !receipt_no.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let next = receipt_no.parse::<i64>().ok()?.checked_add(1)?;
    Some(format!("{next:0width$}", width = receipt_no.len()))
}

/// Booklet numbers skipped between the session's first and last receipt. A
/// number used in any other session of the semester is not a gap.
fn gaps(conn: &Connection, s: &Session) -> Res<Vec<String>> {
    let first = s
        .first_receipt_no
        .as_deref()
        .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse::<i64>().ok());
    let bounds: (Option<i64>, Option<i64>) = conn.query_row(
        "SELECT MIN(serial), MAX(serial) FROM collection_receipt WHERE session_id = ?1",
        [s.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (Some(low), Some(high)) = bounds else {
        return Ok(Vec::new());
    };
    let from = first.map_or(low, |f| f.min(low));
    let used: Vec<i64> = conn
        .prepare(
            "SELECT DISTINCT c.serial FROM collection_receipt c JOIN enrollment_session s ON s.id = ?1
              WHERE c.semester_id = s.semester_id AND c.serial BETWEEN ?2 AND ?3 ORDER BY c.serial",
        )?
        .query_map([s.id, from, high], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    // As printed in the booklet, leading zeros included.
    let width = s.first_receipt_no.as_deref().map_or(0, str::len);
    Ok(number_ranges(&used, from, width))
}

/// The numbers missing from a sorted list that should start at `from`.
pub(crate) fn number_ranges(used: &[i64], from: i64, width: usize) -> Vec<String> {
    let mut expected = from;
    let mut out = Vec::new();
    for &n in used {
        match n - expected {
            0 => {}
            1 => out.push(format!("{expected:0width$}")),
            _ => out.push(format!("{expected:0width$} to {:0width$}", n - 1)),
        }
        expected = n + 1;
    }
    out
}

pub fn start_session(conn: &mut Connection, input: &SessionInput) -> Res<i64> {
    parse_date("The date", &input.date)?;
    let first = required("The first receipt number", &input.first_receipt_no)?;
    if !(1..=5).contains(&input.day) {
        return Err(rule("Choose the enrollment day."));
    }
    if input.opening_cash < 0 {
        return Err(rule("The starting cash can't be negative."));
    }
    let collectors: Vec<&str> = input
        .collectors
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .collect();
    if collectors.is_empty() {
        return Err(rule("Enter who is collecting."));
    }
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let mandatory: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM fee_item WHERE semester_id = ?1 AND optional = 0)",
        [sem.id],
        |r| r.get(0),
    )?;
    if !mandatory {
        return Err(rule("Set this semester's fees first."));
    }
    let open: Option<i64> = tx
        .query_row(
            "SELECT COALESCE(day, 0) FROM enrollment_session WHERE semester_id = ?1 AND closed_at IS NULL",
            [sem.id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(day) = open {
        return Err(rule(format!(
            "The session \"{}\" has not ended yet. End it before starting a new one.",
            day_label(day)
        )));
    }
    tx.execute(
        "INSERT INTO enrollment_session (semester_id, opened_at, day, held_on, first_receipt_no, opening_cash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![sem.id, now(), input.day, input.date, first, input.opening_cash],
    )?;
    let id = tx.last_insert_rowid();
    for (i, name) in collectors.iter().enumerate() {
        tx.execute(
            "INSERT INTO enrollment_session_collector (session_id, position, name) VALUES (?1, ?2, ?3)",
            params![id, i as i64 + 1, name],
        )?;
    }
    audit(
        &tx,
        "start_session",
        "enrollment_session",
        Some(id),
        None,
        Some(serde_json::to_value(input)?),
    )?;
    tx.commit()?;
    Ok(id)
}

pub fn pause_session(conn: &mut Connection, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    if load_session(&tx, id)?.state != "running" {
        return Err(rule("This session is not running."));
    }
    tx.execute(
        "UPDATE enrollment_session SET paused_at = ?1 WHERE id = ?2",
        params![now(), id],
    )?;
    audit(
        &tx,
        "pause_session",
        "enrollment_session",
        Some(id),
        None,
        None,
    )?;
    tx.commit()?;
    Ok(())
}

pub fn resume_session(conn: &mut Connection, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    match load_session(&tx, id)?.state {
        "paused" => {}
        "ended" => {
            return Err(rule(
                "An ended session can't be reopened. Start a new session for the same day.",
            ))
        }
        _ => return Err(rule("This session is already running.")),
    }
    tx.execute(
        "UPDATE enrollment_session SET paused_at = NULL WHERE id = ?1",
        [id],
    )?;
    audit(
        &tx,
        "resume_session",
        "enrollment_session",
        Some(id),
        None,
        None,
    )?;
    tx.commit()?;
    Ok(())
}

/// Ends a running or paused session for good. A cash difference is recorded,
/// not posted: the treasurer finds the wrong receipt and corrects that.
///
/// `pieces` is the count by bill and coin, in centavos and number of pieces.
/// Empty when only the total was typed.
pub fn end_session(
    conn: &mut Connection,
    id: i64,
    counted_cash: i64,
    pieces: &[(i64, i64)],
) -> Res<Session> {
    let pieces = check_pieces(pieces, counted_cash)?;
    let tx = conn.transaction()?;
    let s = load_session(&tx, id)?;
    if s.state == "ended" {
        return Err(rule("This session has already ended."));
    }
    tx.execute(
        "UPDATE enrollment_session
            SET paused_at = NULL, expected_cash = ?1, counted_cash = ?2, closed_at = ?3 WHERE id = ?4",
        params![s.expected_cash, counted_cash, now(), id],
    )?;
    audit(
        &tx,
        "end_session",
        "enrollment_session",
        Some(id),
        None,
        Some(json!({ "expected": s.expected_cash, "counted": counted_cash })),
    )?;
    save_count(&tx, id, &pieces)?;
    let ended = load_session(&tx, id)?;
    tx.commit()?;
    Ok(ended)
}

// ---------------------------------------------------------------------------
// Collecting
// ---------------------------------------------------------------------------

pub(crate) fn running(tx: &Transaction, id: i64, date: &str) -> Res<Session> {
    let s = load_session(tx, id)?;
    match s.state {
        "running" => {}
        "paused" => return Err(rule("The session is paused. Resume it first.")),
        _ => return Err(rule("The session has ended. Start a new one.")),
    }
    check_order("The session", &s.date, "The date", date)?;
    Ok(s)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectInput {
    pub session_id: i64,
    pub member_id: i64,
    /// Optional items taken, such as the shirt. Fixed after the first payment.
    pub optional_items: Vec<i64>,
    pub amount: i64,
    pub receipt_no: String,
    pub date: String,
    pub received_by: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collected {
    pub entry_id: i64,
    /// Still owed after this payment.
    pub balance: i64,
}

/// Enrolls the member if they are not yet enrolled this semester, and records
/// what they paid. A member who paid in part pays the rest the same way.
pub fn collect(conn: &mut Connection, input: &CollectInput) -> Res<Collected> {
    let receipt_no = required("The receipt number", &input.receipt_no)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let session = running(&tx, input.session_id, &input.date)?;
    let member = tx
        .query_row(
            "SELECT last_name, first_name, middle_name, suffix, year_level FROM member
              WHERE id = ?1 AND anonymized_at IS NULL",
            [input.member_id],
            |r| {
                let (last, first): (String, String) = (r.get(0)?, r.get(1)?);
                let (middle, suffix): (Option<String>, Option<String>) = (r.get(2)?, r.get(3)?);
                Ok((
                    full_name(&last, &first, middle.as_deref(), suffix.as_deref()),
                    r.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .optional()?;
    let (name, level) = member.ok_or_else(|| rule("That member does not exist."))?;
    let existing: Option<(i64, i64)> = tx
        .query_row(
            "SELECT enrollment_id, paid FROM enrollment_balance WHERE semester_id = ?1 AND member_id = ?2",
            [sem.id, input.member_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (enrollment, first) = match existing {
        Some((id, 0)) => {
            // Everything paid earlier was undone, so this is a new start.
            postings::set_optional_items(&tx, id, &input.optional_items)?;
            tx.execute(
                "UPDATE enrollment SET session_id = ?1, enrolled_on = ?2, year_level = ?3 WHERE id = ?4",
                params![session.id, input.date, level, id],
            )?;
            courses::follow(&tx, input.member_id)?;
            (id, true)
        }
        Some((id, _)) => {
            if let Some(note) = open_fee_note(&tx, id)? {
                return Err(rule(format!(
                    "{name} signed a promissory note for the {} left. Record its payment on the Promissory notes page.",
                    php(note)
                )));
            }
            (id, false)
        }
        None => {
            let id = postings::enroll_member(
                &tx,
                sem.id,
                input.member_id,
                &input.optional_items,
                Some(session.id),
                level.as_deref(),
                &input.date,
            )?;
            (id, true)
        }
    };
    let (charged, paid) = balance(&tx, enrollment)?;
    check_amount(&tx, sem.id, &name, input.amount, charged, paid, first)?;
    let entry_id = postings::record_collection(
        &tx,
        &Collection {
            semester_id: sem.id,
            date: &input.date,
            receipt_no: &receipt_no,
            payer_member_id: Some(input.member_id),
            payer_name: &name,
            received_by: clean(&input.received_by).as_deref(),
            session_id: Some(session.id),
            category_id: enrollment_category(&tx)?,
            items: vec![Pay::Enrollment {
                enrollment_id: enrollment,
                amount: input.amount,
            }],
        },
        &now(),
    )?;
    audit(
        &tx,
        "collect",
        "journal_entry",
        Some(entry_id),
        None,
        Some(serde_json::to_value(input)?),
    )?;
    tx.commit()?;
    Ok(Collected {
        entry_id,
        balance: charged - paid - input.amount,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EarlierPayment {
    pub enrollment_id: i64,
    /// Everything still owed on it.
    pub amount: i64,
    pub receipt_no: String,
    pub date: String,
    pub received_by: Option<String>,
    /// The running session whose cash box the money went into.
    pub session_id: Option<i64>,
}

/// Records the rest of the fees of a closed semester. The money goes into
/// this semester's funds of the same kind.
pub fn collect_earlier(conn: &mut Connection, input: &EarlierPayment) -> Res<i64> {
    let receipt_no = required("The receipt number", &input.receipt_no)?;
    parse_date("The date", &input.date)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let (member, enrolled_on): (i64, String) = tx
        .query_row(
            "SELECT e.member_id, e.enrolled_on FROM enrollment e JOIN semester s ON s.id = e.semester_id
              WHERE e.id = ?1 AND s.status = 'closed'",
            [input.enrollment_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That is not a balance of an earlier semester."))?;
    let name = crate::fines::member_name(&tx, member)?;
    check_order("The enrollment", &enrolled_on, "The date", &input.date)?;
    if open_fee_note(&tx, input.enrollment_id)?.is_some() {
        return Err(rule(format!(
            "{name} signed a promissory note for this. Record its payment on the Promissory notes page."
        )));
    }
    let (charged, paid) = balance(&tx, input.enrollment_id)?;
    if charged <= paid {
        return Err(rule(format!("{name} has already paid in full.")));
    }
    if input.amount != charged - paid {
        return Err(rule(format!(
            "{name} owes {}, not {}.",
            php(charged - paid),
            php(input.amount)
        )));
    }
    if let Some(s) = input.session_id {
        running(&tx, s, &input.date)?;
    }
    let entry = postings::record_collection(
        &tx,
        &Collection {
            semester_id: sem.id,
            date: &input.date,
            receipt_no: &receipt_no,
            payer_member_id: Some(member),
            payer_name: &name,
            received_by: clean(&input.received_by).as_deref(),
            session_id: input.session_id,
            category_id: enrollment_category(&tx)?,
            items: vec![Pay::Enrollment {
                enrollment_id: input.enrollment_id,
                amount: input.amount,
            }],
        },
        &now(),
    )?;
    audit(
        &tx,
        "collect_earlier",
        "journal_entry",
        Some(entry),
        None,
        Some(serde_json::to_value(input)?),
    )?;
    tx.commit()?;
    Ok(entry)
}

fn enrollment_category(conn: &Connection) -> Res<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM income_category WHERE code = 'ENROLLMENT'",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

fn balance(conn: &Connection, enrollment: i64) -> Res<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT charged, paid FROM enrollment_balance WHERE enrollment_id = ?1",
        [enrollment],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

fn check_amount(
    conn: &Connection,
    semester: i64,
    name: &str,
    amount: i64,
    charged: i64,
    paid: i64,
    first: bool,
) -> Res<()> {
    let owed = charged - paid;
    if owed <= 0 {
        return Err(rule(format!("{name} has already paid in full.")));
    }
    if amount <= 0 {
        return Err(rule("The payment must be more than zero."));
    }
    if amount > owed {
        return Err(rule(format!(
            "{name} owes {}, so {} is too much.",
            php(owed),
            php(amount)
        )));
    }
    if first {
        let bp: i64 = conn.query_row(
            "SELECT pn_min_payment_bp FROM semester WHERE id = ?1",
            [semester],
            |r| r.get(0),
        )?;
        let least = rules::min_share(charged, bp);
        if amount < least {
            return Err(rule(format!(
                "The first payment must be at least {}, {}% of {}.",
                php(least),
                crate::text::quantity(bp * 10),
                php(charged)
            )));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionInput {
    pub entry_id: i64,
    pub amount: i64,
    pub receipt_no: String,
    pub date: String,
    pub reason: String,
    pub recorded_by: String,
}

/// Fixes a payment keyed with the wrong amount or receipt number, also after
/// its session ended. The original stays on record beside its reversal. For
/// the wrong member, undo the receipt and collect again.
pub fn correct(conn: &mut Connection, input: &CorrectionInput) -> Res<i64> {
    let receipt_no = required("The receipt number", &input.receipt_no)?;
    let reason = required("A reason", &input.reason)?;
    let by = required("Who recorded it", &input.recorded_by)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let o = receipt_of(&tx, input.entry_id)?;
    check_order("The receipt", &o.date, "The date", &input.date)?;
    if input.amount != o.amount {
        check_no_note_after(&tx, input.entry_id)?;
    }
    let (charged, paid) = balance(&tx, o.enrollment)?;
    let before = paid - o.amount;
    check_amount(
        &tx,
        sem.id,
        &o.payer,
        input.amount,
        charged,
        before,
        before == 0,
    )?;
    let (reversal, entry) = postings::correct_collection(
        &tx,
        input.entry_id,
        &Collection {
            semester_id: sem.id,
            date: &input.date,
            receipt_no: &receipt_no,
            payer_member_id: o.member,
            payer_name: &o.payer,
            received_by: o.received_by.as_deref(),
            session_id: o.session,
            category_id: enrollment_category(&tx)?,
            items: vec![Pay::Enrollment {
                enrollment_id: o.enrollment,
                amount: input.amount,
            }],
        },
        &reason,
        &by,
        &now(),
    )?;
    audit(
        &tx,
        "correct_collection",
        "journal_entry",
        Some(input.entry_id),
        None,
        Some(json!({ "reversal": reversal, "replacement": entry, "input": input })),
    )?;
    tx.commit()?;
    Ok(entry)
}

struct Original {
    enrollment: i64,
    amount: i64,
    date: String,
    payer: String,
    member: Option<i64>,
    received_by: Option<String>,
    session: Option<i64>,
}

fn receipt_of(conn: &Connection, entry: i64) -> Res<Original> {
    let found: Option<(Original, bool)> = conn
        .query_row(
            "SELECT p.enrollment_id, p.amount, c.receipt_date, c.payer_name, c.payer_member_id, c.received_by,
                    c.session_id, a.status = 'reversed'
               FROM collection_receipt c JOIN payment p ON p.entry_id = c.entry_id
               JOIN collection_receipt_audit a ON a.receipt_id = c.id
              WHERE c.entry_id = ?1 AND p.enrollment_id IS NOT NULL
                AND (SELECT COUNT(*) FROM payment WHERE entry_id = c.entry_id) = 1",
            [entry],
            |r| {
                Ok((
                    Original {
                        enrollment: r.get(0)?,
                        amount: r.get(1)?,
                        date: r.get(2)?,
                        payer: r.get(3)?,
                        member: r.get(4)?,
                        received_by: r.get(5)?,
                        session: r.get(6)?,
                    },
                    r.get(7)?,
                ))
            },
        )
        .optional()?;
    match found {
        None => Err(rule("That is not an enrollment receipt.")),
        Some((_, true)) => Err(rule("That receipt was already undone.")),
        Some((o, false)) => Ok(o),
    }
}

/// Undoes a receipt that should not exist, such as one for the wrong member.
pub fn undo(conn: &mut Connection, entry: i64, date: &str, reason: &str, by: &str) -> Res<i64> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let o = receipt_of(&tx, entry)?;
    check_order("The receipt", &o.date, "The date", date)?;
    check_no_note_after(&tx, entry)?;
    let id = postings::reverse_entry(&tx, entry, date, &reason, &by, &now())?;
    audit(
        &tx,
        "undo_collection",
        "journal_entry",
        Some(entry),
        None,
        Some(json!({ "reversal": id, "reason": reason, "recordedBy": by })),
    )?;
    tx.commit()?;
    Ok(id)
}

/// Records a spoiled booklet page, so its number is not reported as skipped.
/// Outside an enrollment session it has no session.
pub fn void_receipt(
    conn: &mut Connection,
    session_id: Option<i64>,
    receipt_no: &str,
    date: &str,
) -> Res<()> {
    let receipt_no = required("The receipt number", receipt_no)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    match session_id {
        Some(id) => {
            running(&tx, id, date)?;
        }
        None => {
            parse_date("The date", date)?;
        }
    }
    let used: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM collection_receipt_audit
                         WHERE semester_id = ?1 AND receipt_no = ?2 AND status <> 'reversed')",
        params![sem.id, receipt_no],
        |r| r.get(0),
    )?;
    if used {
        return Err(rule(format!(
            "Receipt {receipt_no} is already recorded this semester."
        )));
    }
    tx.execute(
        "INSERT INTO collection_receipt (semester_id, receipt_no, receipt_date, status, payer_name, session_id, created_at)
         VALUES (?1, ?2, ?3, 'void', 'Spoiled receipt', ?4, ?5)",
        params![sem.id, receipt_no, date, session_id, now()],
    )?;
    let id = tx.last_insert_rowid();
    audit(
        &tx,
        "void_receipt",
        "collection_receipt",
        Some(id),
        None,
        Some(json!({ "receiptNo": receipt_no })),
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_numbers_follow() {
        assert_eq!(following("0099").as_deref(), Some("0100"));
        assert_eq!(following("999").as_deref(), Some("1000"));
        assert_eq!(following("A-12"), None);
        assert_eq!(following(""), None);
    }

    #[test]
    fn names_as_listed() {
        assert_eq!(
            full_name("Cruz", "Ana", Some("ñora"), Some("Jr.")),
            "Cruz, Ana Ñ. Jr."
        );
        assert_eq!(full_name("Cruz", "Ana", None, None), "Cruz, Ana");
    }
}
