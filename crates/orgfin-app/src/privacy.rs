// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Data Privacy Act of 2012 (RA 10173) asks of the books: a notice
//! to give to members, a copy of everything kept about one member, and taking
//! a former member's details out once they are no longer needed.
//!
//! Removing details keeps every amount, date and receipt number, so the books
//! still balance. What it can't reach is said in the notice: scans that were
//! attached, reasons typed by officers in the change history, printed papers,
//! and backups made before.

use std::collections::HashMap;
use std::fs;

use orgfin_db::numbering;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use rust_xlsxwriter::{Format, FormatBorder, Workbook};
use serde::Serialize;
use serde_json::{json, Value};

use crate::clearance::debts;
use crate::common::{
    audit, now, open_semester, parse_date, required, rule, semester_label, term_label, total, Res,
};
use crate::documents::{self, Issued};
use crate::enrollment::{full_name, year_label};
use crate::fines::member_name;
use crate::membership::FileKind;
use crate::notes::{full_page, person};
use crate::render;
use crate::store::Store;
use crate::text::{long_date, php};

// ---------------------------------------------------------------------------
// When details can be removed
// ---------------------------------------------------------------------------

/// The last day anything was recorded about each member: the end of a semester
/// they enrolled in, a receipt, a note, an event, or the day they were added.
fn last_records(conn: &Connection) -> Res<HashMap<i64, String>> {
    let rows = conn
        .prepare(
            "SELECT member, MAX(day) FROM (
                 SELECT id AS member, substr(created_at, 1, 10) AS day FROM member
                 UNION ALL SELECT e.member_id, COALESCE(c.closed_on, s.ends_on, s.starts_on)
                             FROM enrollment e JOIN semester s ON s.id = e.semester_id
                             LEFT JOIN semester_closing c ON c.semester_id = s.id
                 UNION ALL SELECT payer_member_id, receipt_date FROM collection_receipt
                            WHERE payer_member_id IS NOT NULL
                 UNION ALL SELECT member_id, due_on FROM promissory_note
                 UNION ALL SELECT f.member_id, v.held_on FROM fine f JOIN fine_event v ON v.id = f.fine_event_id)
              GROUP BY member",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn retention(conn: &Connection) -> Res<Option<u32>> {
    let years: Option<i64> = conn.query_row("SELECT retention_years FROM org", [], |r| r.get(0))?;
    Ok(years.and_then(|y| u32::try_from(y).ok()))
}

fn years_after(day: &str, years: u32) -> Res<String> {
    let end = parse_date("The last record", day)?
        .checked_add_months(chrono::Months::new(12 * years))
        .ok_or_else(|| rule("The date is too far ahead."))?;
    Ok(end.format("%Y-%m-%d").to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub last_record: String,
    /// Kept until this day. `None` until the organization sets a period.
    pub keep_until: Option<String>,
    /// Why the details can't be removed now.
    pub blocked: Option<String>,
}

fn standing(
    conn: &Connection,
    member: i64,
    last_record: String,
    owed: i64,
    today: &str,
) -> Res<Standing> {
    let keep_until = match retention(conn)? {
        Some(years) => Some(years_after(&last_record, years)?),
        None => None,
    };
    let enrolled: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM enrollment e JOIN semester s ON s.id = e.semester_id
                         WHERE e.member_id = ?1 AND s.status = 'open')",
        [member],
        |r| r.get(0),
    )?;
    let blocked = if owed > 0 {
        Some(format!("They still owe {}.", php(owed)))
    } else if enrolled {
        Some("They are enrolled this semester.".to_owned())
    } else {
        match &keep_until {
            None => Some(
                "Set how long members' details are kept first, in Settings, under Privacy."
                    .to_owned(),
            ),
            Some(day) if day.as_str() >= today => {
                Some(format!("Their details are kept until {}.", long_date(day)))
            }
            Some(_) => None,
        }
    };
    Ok(Standing {
        last_record,
        keep_until,
        blocked,
    })
}

/// Whether one member's details can be removed today.
pub fn check(conn: &Connection, member: i64, today: &str) -> Res<Standing> {
    parse_date("The date", today)?;
    member_name(conn, member)?;
    let last = last_records(conn)?.remove(&member).unwrap_or_default();
    let owed = total(
        debts(conn)?
            .remove(&member)
            .unwrap_or_default()
            .iter()
            .map(|d| d.amount),
    )?;
    standing(conn, member, last, owed, today)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Due {
    pub member_id: i64,
    pub student_id: Option<String>,
    pub name: String,
    pub last_record: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub member_id: i64,
    pub at: String,
    pub by: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Privacy {
    /// Former members whose period has passed, by name.
    pub due: Vec<Due>,
    /// Newest first.
    pub removed: Vec<Removed>,
}

pub fn overview(conn: &Connection, today: &str) -> Res<Privacy> {
    parse_date("The date", today)?;
    let mut due = Vec::new();
    if retention(conn)?.is_some() {
        let mut last = last_records(conn)?;
        let mut debts = debts(conn)?;
        let members: Vec<(i64, Option<String>, String)> = conn
            .prepare(
                "SELECT id, student_id, last_name, first_name, middle_name, suffix FROM member
                  WHERE anonymized_at IS NULL ORDER BY last_name COLLATE NOCASE, first_name COLLATE NOCASE, id",
            )?
            .query_map([], |r| {
                let (last, first): (String, String) = (r.get(2)?, r.get(3)?);
                let (middle, suffix): (Option<String>, Option<String>) = (r.get(4)?, r.get(5)?);
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    full_name(&last, &first, middle.as_deref(), suffix.as_deref()),
                ))
            })?
            .collect::<Result<_, _>>()?;
        for (id, student_id, name) in members {
            let owed = total(
                debts
                    .remove(&id)
                    .unwrap_or_default()
                    .iter()
                    .map(|d| d.amount),
            )?;
            let s = standing(conn, id, last.remove(&id).unwrap_or_default(), owed, today)?;
            if s.blocked.is_none() {
                due.push(Due {
                    member_id: id,
                    student_id,
                    name,
                    last_record: s.last_record,
                });
            }
        }
    }
    let removed = conn
        .prepare(
            "SELECT entity_id, at, COALESCE(json_extract(after_json, '$.by'), '') FROM audit_log
              WHERE action = 'remove_member_details' ORDER BY id DESC",
        )?
        .query_map([], |r| {
            Ok(Removed {
                member_id: r.get(0)?,
                at: r.get(1)?,
                by: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Privacy { due, removed })
}

// ---------------------------------------------------------------------------
// Removing
// ---------------------------------------------------------------------------

/// Takes a former member's personal details out of the books for good. The
/// member stays as a number, so every amount still has an owner.
pub fn remove(conn: &mut Connection, store: &Store, member: i64, by: &str, today: &str) -> Res<()> {
    let by = required("Who removes them", by)?;
    // Freed space is overwritten, so the old text can't be read from the file.
    let on = |r: &rusqlite::Row| r.get::<_, i64>(0);
    conn.query_row("PRAGMA secure_delete = ON", [], on)?;
    let tx = conn.transaction()?;
    let state = check(&tx, member, today)?;
    if let Some(why) = state.blocked {
        return Err(rule(format!("These details can't be removed yet. {why}")));
    }
    let files = blank(&tx, member)?;
    audit(
        &tx,
        "remove_member_details",
        "member",
        Some(member),
        None,
        Some(json!({ "by": by, "lastRecord": state.last_record })),
    )?;
    tx.commit()?;
    // Nothing points at these files anymore. One that can't be deleted now,
    // such as one open in a viewer, is not a reason to undo the rest.
    let left: Vec<&String> = files
        .iter()
        .filter(|f| {
            fs::remove_file(store.dir.join(f))
                .is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound)
        })
        .collect();
    // The write-ahead log still has the old text until it is folded in.
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    if !left.is_empty() {
        return Err(rule(format!(
            "The details were removed, but {} stored PDF could not be deleted. Close it in the PDF viewer, then delete it from the data folder: {}",
            left.len(),
            left.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(", ")
        )));
    }
    Ok(())
}

/// Blanks the details and returns the stored PDFs that held them.
fn blank(tx: &Transaction, member: i64) -> Res<Vec<String>> {
    let label = format!("Former member, no. {member}");
    tx.execute(
        "UPDATE collection_receipt SET payer_name = ?1 WHERE payer_member_id = ?2",
        params![label, member],
    )?;
    tx.execute(
        "UPDATE promissory_note SET explanation = NULL WHERE member_id = ?1",
        [member],
    )?;
    tx.execute(
        "UPDATE fine SET waived_reason = 'Removed' WHERE member_id = ?1 AND waived_reason IS NOT NULL",
        [member],
    )?;
    tx.execute(
        "UPDATE enrollment SET track = NULL WHERE member_id = ?1",
        [member],
    )?;
    let papers: Vec<(i64, String, Option<i64>)> = tx
        .prepare(
            "SELECT id, data_json, pdf_attachment_id FROM document
              WHERE doc_type IN ('PN', 'PNF', 'FC', 'SA') AND json_extract(data_json, '$.memberId') = ?1",
        )?
        .query_map([member], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut files = Vec::new();
    for (id, data, pdf) in papers {
        let mut data: Value = serde_json::from_str(&data)?;
        data["name"] = json!(label);
        for key in ["studentId", "year", "course", "track"] {
            data[key] = Value::Null;
        }
        if data.get("explanation").is_some() {
            data["explanation"] = json!("");
        }
        tx.execute(
            "UPDATE document SET data_json = ?1, pdf_attachment_id = NULL, redacted_at = ?2 WHERE id = ?3",
            params![data.to_string(), now(), id],
        )?;
        let Some(pdf) = pdf else { continue };
        let path: String = tx.query_row(
            "SELECT rel_path FROM attachment WHERE id = ?1",
            [pdf],
            |r| r.get(0),
        )?;
        // Refused when someone also attached the same PDF to a record.
        if tx
            .execute("DELETE FROM attachment WHERE id = ?1", [pdf])
            .is_ok()
        {
            files.push(path);
        }
    }
    tx.execute(
        "UPDATE member SET student_id = NULL, last_name = 'Former member', first_name = ?1, middle_name = NULL,
                suffix = NULL, year_level = NULL, course_id = NULL, track_id = NULL, track = NULL, anonymized_at = ?2
          WHERE id = ?3",
        params![format!("no. {member}"), now(), member],
    )?;
    Ok(files)
}

// ---------------------------------------------------------------------------
// A copy for the member
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Section {
    title: &'static str,
    head: Vec<&'static str>,
    /// Relative widths on paper.
    widths: Vec<f64>,
    rows: Vec<Vec<String>>,
}

fn section(
    title: &'static str,
    columns: &[(&'static str, f64)],
    rows: Vec<Vec<String>>,
) -> Section {
    Section {
        title,
        head: columns.iter().map(|c| c.0).collect(),
        widths: columns.iter().map(|c| c.1).collect(),
        rows,
    }
}

/// Everything recorded about one member.
fn sections(conn: &Connection, member: i64) -> Res<Vec<Section>> {
    let text = |v: Option<String>| v.unwrap_or_default();
    let details = conn.query_row(
        "SELECT m.last_name, m.first_name, m.middle_name, m.suffix, m.student_id, m.year_level,
                COALESCE(c.full_name, c.name), COALESCE(t.name, m.track), substr(m.created_at, 1, 10)
           FROM member m LEFT JOIN course c ON c.id = m.course_id LEFT JOIN track t ON t.id = m.track_id
          WHERE m.id = ?1",
        [member],
        |r| {
            let level: Option<String> = r.get(5)?;
            Ok([
                ("Last name", r.get(0)?),
                ("First name", r.get(1)?),
                ("Middle name", text(r.get(2)?)),
                ("Suffix", text(r.get(3)?)),
                ("Student ID", text(r.get(4)?)),
                ("Year level", year_label(level.as_deref()).to_owned()),
                ("Course", text(r.get(6)?)),
                ("Track", text(r.get(7)?)),
                ("On record since", long_date(&r.get::<_, String>(8)?)),
            ])
        },
    )?;
    let enrollments = conn
        .prepare(
            "SELECT s.term, y.label, e.enrolled_on, e.year_level, c.name, COALESCE(t.name, e.track), b.charged, b.paid,
                    (SELECT group_concat(i.name, ', ') FROM enrollment_charge x JOIN fee_item i ON i.id = x.fee_item_id
                      WHERE x.enrollment_id = e.id)
               FROM enrollment e JOIN enrollment_balance b ON b.enrollment_id = e.id
               JOIN semester s ON s.id = e.semester_id JOIN academic_year y ON y.id = s.academic_year_id
               LEFT JOIN course c ON c.id = e.course_id LEFT JOIN track t ON t.id = e.track_id
              WHERE e.member_id = ?1 ORDER BY e.enrolled_on",
        )?
        .query_map([member], |r| {
            let level: Option<String> = r.get(3)?;
            let course: Vec<String> = [r.get::<_, Option<String>>(4)?, r.get(5)?]
                .into_iter()
                .flatten()
                .collect();
            Ok(vec![
                format!(
                    "{}, AY {}",
                    term_label(&r.get::<_, String>(0)?),
                    r.get::<_, String>(1)?
                ),
                long_date(&r.get::<_, String>(2)?),
                year_label(level.as_deref()).to_owned(),
                course.join(", "),
                text(r.get(8)?),
                php(r.get(6)?),
                php(r.get(7)?),
            ])
        })?
        .collect::<Result<_, _>>()?;
    let payments = conn
        .prepare(
            "SELECT c.receipt_date, c.receipt_no, c.payer_name,
                    (SELECT CASE WHEN p.fine_id IS NOT NULL THEN 'Fines'
                                 WHEN p.promissory_note_id IS NOT NULL THEN 'Promissory note' ELSE 'Fees' END
                       FROM payment p WHERE p.entry_id = c.entry_id LIMIT 1),
                    (SELECT COALESCE(SUM(p.amount), 0) FROM payment p WHERE p.entry_id = c.entry_id),
                    c.received_by, a.status
               FROM collection_receipt c JOIN collection_receipt_audit a ON a.receipt_id = c.id
              WHERE c.payer_member_id = ?1 ORDER BY c.receipt_date, c.id",
        )?
        .query_map([member], |r| {
            Ok(vec![
                long_date(&r.get::<_, String>(0)?),
                r.get(1)?,
                r.get(2)?,
                text(r.get(3)?),
                php(r.get(4)?),
                text(r.get(5)?),
                match r.get::<_, String>(6)?.as_str() {
                    "reversed" => "Undone",
                    "replacement" => "Corrected",
                    _ => "",
                }
                .to_owned(),
            ])
        })?
        .collect::<Result<_, _>>()?;
    let missed = |v: Option<bool>| match v {
        None => "Not recorded",
        Some(true) => "Missed",
        Some(false) => "Present",
    };
    let fines = conn
        .prepare(
            "SELECT e.name, e.held_on, f.missed_sign_in, f.missed_sign_out, d.amount, f.waived_reason, f.waived_on
               FROM fine f JOIN fine_event e ON e.id = f.fine_event_id JOIN fine_due d ON d.fine_id = f.id
              WHERE f.member_id = ?1 ORDER BY e.held_on, e.id",
        )?
        .query_map([member], |r| {
            Ok(vec![
                r.get(0)?,
                long_date(&r.get::<_, String>(1)?),
                missed(r.get(2)?).to_owned(),
                missed(r.get(3)?).to_owned(),
                php(r.get(4)?),
                match r.get::<_, Option<String>>(5)? {
                    Some(why) => format!("Waived: {why}"),
                    None => String::new(),
                },
            ])
        })?
        .collect::<Result<_, _>>()?;
    let notes = conn
        .prepare(
            "SELECT COALESCE(d.number, n.import_reference, ''), n.kind, n.amount, n.issued_on, n.due_on, n.status,
                    n.reason, n.explanation, n.approved_by
               FROM promissory_note n LEFT JOIN document d ON d.id = n.document_id
              WHERE n.member_id = ?1 ORDER BY n.issued_on, n.id",
        )?
        .query_map([member], |r| {
            let reason = match r.get::<_, Option<String>>(6)?.as_deref() {
                Some("hardship") => "Financial hardship. ",
                Some("pending_disbursement") => "Confirmed pending disbursement. ",
                Some("emergency") => "Special emergency. ",
                _ => "",
            };
            Ok(vec![
                r.get(0)?,
                if r.get::<_, String>(1)? == "fines" {
                    "Fines"
                } else {
                    "Fees"
                }
                .to_owned(),
                php(r.get(2)?),
                long_date(&r.get::<_, String>(3)?),
                long_date(&r.get::<_, String>(4)?),
                match r.get::<_, String>(5)?.as_str() {
                    "open" => "Unpaid",
                    "paid" => "Paid",
                    _ => "Void",
                }
                .to_owned(),
                format!("{reason}{}", text(r.get(7)?)),
                text(r.get(8)?),
            ])
        })?
        .collect::<Result<_, _>>()?;
    let papers = conn
        .prepare(
            "SELECT number, doc_type, issued_on, status FROM document
              WHERE doc_type IN ('FC', 'SA') AND json_extract(data_json, '$.memberId') = ?1 ORDER BY id",
        )?
        .query_map([member], |r| {
            Ok(vec![
                r.get(0)?,
                if r.get::<_, String>(1)? == "FC" {
                    "Financial Clearance"
                } else {
                    "Statement of Account"
                }
                .to_owned(),
                long_date(&r.get::<_, String>(2)?),
                if r.get::<_, String>(3)? == "void" {
                    "Void"
                } else {
                    ""
                }
                .to_owned(),
            ])
        })?
        .collect::<Result<_, _>>()?;
    Ok(vec![
        section(
            "Details",
            &[("What", 1.0), ("On record", 3.0)],
            details
                .into_iter()
                .map(|(what, value)| vec![what.to_owned(), value])
                .collect(),
        ),
        section(
            "Enrollments",
            &[
                ("Semester", 1.6),
                ("Enrolled on", 1.3),
                ("Year level", 0.9),
                ("Course and track", 1.4),
                ("Fees", 1.4),
                ("Charged", 1.1),
                ("Paid", 1.1),
            ],
            enrollments,
        ),
        section(
            "Payments",
            &[
                ("Date", 1.4),
                ("Receipt no.", 0.9),
                ("Name on the receipt", 1.8),
                ("For", 1.1),
                ("Amount", 1.1),
                ("Received by", 1.4),
                ("Note", 0.8),
            ],
            payments,
        ),
        section(
            "Attendance and fines",
            &[
                ("Event", 2.0),
                ("Date", 1.3),
                ("Sign-in", 0.9),
                ("Sign-out", 0.9),
                ("Fine", 1.0),
                ("Note", 1.6),
            ],
            fines,
        ),
        section(
            "Promissory notes",
            &[
                ("Number", 1.7),
                ("For", 0.6),
                ("Amount", 1.0),
                ("Date", 1.2),
                ("Promised date", 1.2),
                ("Status", 0.7),
                ("Reason", 1.8),
                ("Approved by", 1.2),
            ],
            notes,
        ),
        section(
            "Clearances and statements",
            &[
                ("Number", 2.0),
                ("Paper", 1.6),
                ("Date", 1.3),
                ("Note", 0.8),
            ],
            papers,
        ),
    ])
}

/// Everything recorded about one member, as a file to give them. It takes a
/// number, but no second copy is kept.
pub fn export(
    conn: &mut Connection,
    store: &Store,
    member: i64,
    format: FileKind,
    today: &str,
    save: impl FnOnce(&[u8]) -> Res<()>,
) -> Res<String> {
    parse_date("The date", today)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    member_name(&tx, member)?;
    let sections = sections(&tx, member)?;
    let number = numbering::next_number(&tx, "MD", &sem.ay_code, today)?.number;
    let bytes = match format {
        FileKind::Xlsx => {
            let org: String = tx.query_row("SELECT name FROM org", [], |r| r.get(0))?;
            xlsx(&sections, &org, &number, today)?
        }
        FileKind::Pdf => {
            let mut data = person(&tx, member)?;
            data["number"] = json!(number);
            data["date"] = json!(long_date(today));
            data["semester"] = json!(semester_label(&tx, &sem)?);
            data["sections"] = serde_json::to_value(&sections)?;
            data["letterhead"] = full_page(&tx)?;
            render::render(&tx, store, "member-data", &data)?
        }
    };
    audit(
        &tx,
        "export_member_data",
        "member",
        Some(member),
        None,
        Some(json!({ "number": number, "format": format })),
    )?;
    save(&bytes)?;
    tx.commit()?;
    Ok(number)
}

fn xlsx(sections: &[Section], org: &str, number: &str, today: &str) -> Res<Vec<u8>> {
    let mut book = Workbook::new();
    let bold = Format::new().set_bold();
    let head = Format::new()
        .set_bold()
        .set_border_bottom(FormatBorder::Thin);
    for s in sections {
        let sheet = book.add_worksheet();
        sheet.set_name(s.title)?;
        sheet.write_string_with_format(0, 0, org, &bold)?;
        sheet.write_string(
            1,
            0,
            format!(
                "Member data {number}. Prepared {}. Generated with OrgFin",
                long_date(today)
            ),
        )?;
        for (c, (title, width)) in (0u16..).zip(s.head.iter().zip(&s.widths)) {
            sheet.write_string_with_format(3, c, *title, &head)?;
            sheet.set_column_width(c, 8.0 + 12.0 * width)?;
        }
        for (r, row) in (4u32..).zip(&s.rows) {
            for (c, value) in (0u16..).zip(row) {
                sheet.write_string(r, c, value)?;
            }
        }
        sheet.set_landscape();
        sheet.set_print_fit_to_pages(1, 0);
    }
    Ok(book.save_to_buffer()?)
}

// ---------------------------------------------------------------------------
// The notice for members
// ---------------------------------------------------------------------------

/// The version of the notice's wording, printed on it. Raise it, and the date,
/// when the wording in `notice.typ` changes.
pub const NOTICE_VERSION: &str = "1, December 24, 2026";

/// Prints the privacy notice to give to members, with who to ask and how long
/// their details are kept.
pub fn issue_notice(conn: &mut Connection, store: &Store, date: &str) -> Res<Issued> {
    parse_date("The date", date)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let contact: Option<String> = tx
        .query_row("SELECT privacy_contact FROM org", [], |r| r.get(0))
        .optional()?
        .flatten();
    let (Some(contact), Some(years)) = (contact, retention(&tx)?) else {
        return Err(rule(
            "Enter who members can ask and how long their details are kept, then save. The notice prints both.",
        ));
    };
    let doc = documents::issue(&tx, store, "MPN", &sem, date, None, |number| {
        Ok(json!({
            "number": number,
            "date": long_date(date),
            "version": NOTICE_VERSION,
            "contact": contact,
            "years": years,
            "letterhead": full_page(&tx)?,
        }))
    })?;
    audit(
        &tx,
        "issue_privacy_notice",
        "org",
        Some(1),
        None,
        Some(json!({ "number": doc.number, "date": date })),
    )?;
    tx.commit()?;
    Ok(doc)
}
