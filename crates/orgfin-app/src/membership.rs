// SPDX-License-Identifier: GPL-3.0-or-later
//! The membership list that the Treasurer submits to the Secretary General:
//! who enrolled, as an Excel file or a PDF to sign. It says whether a member
//! paid in full or in part, and never how much (RA 10173: share only what
//! the purpose needs).

use orgfin_db::numbering;
use rusqlite::{params, Connection, OptionalExtension};
use rust_xlsxwriter::{Format, FormatBorder, Workbook, XlsxError};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{audit, internal, open_semester, rule, semester_label, AppError, Res};
use crate::enrollment::{day_label, full_name, year_label};
use crate::notes::full_page;
use crate::render;
use crate::store::Store;
use crate::text::long_date;

const PAID: &str = "Confirmed, paid in full";
const PARTLY: &str = "Confirmed, partly paid";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Xlsx,
    Pdf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub student_id: String,
    pub name: String,
    pub year: &'static str,
    pub course: String,
    pub track: String,
    pub enrolled_on: String,
    pub receipts: String,
    pub status: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberList {
    pub organization: String,
    /// `1st Semester, AY 2026-2027`
    pub semester: String,
    /// One session with its date, or the whole semester.
    pub scope: String,
    pub rows: Vec<Row>,
    /// Year level, paid in full, partly paid. Only levels that have members.
    pub summary: Vec<(&'static str, usize, usize)>,
    /// The same by course, in the order of the course list. Empty while no
    /// member has a course.
    pub courses: Vec<(String, usize, usize)>,
}

/// What the lists call members who have no course yet.
const NO_COURSE: &str = "No course yet";

impl From<XlsxError> for AppError {
    fn from(e: XlsxError) -> Self {
        internal(format!("The Excel file could not be written: {e}"))
    }
}

/// Members enrolled in a session, or in the whole semester. A member is
/// confirmed once something is paid that was not reversed, in full or in part.
pub fn member_list(conn: &Connection, session: Option<i64>) -> Res<MemberList> {
    let sem = open_semester(conn)?;
    let organization: String = conn.query_row("SELECT name FROM org", [], |r| r.get(0))?;
    let scope = match session {
        None => "All enrollment sessions".to_owned(),
        Some(id) => {
            let (day, date): (i64, String) = conn
                .query_row(
                    "SELECT COALESCE(day, 0), COALESCE(held_on, substr(opened_at, 1, 10))
                       FROM enrollment_session WHERE id = ?1 AND semester_id = ?2",
                    [id, sem.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| rule("That enrollment session does not exist."))?;
            format!("{}, {}", day_label(day), long_date(&date))
        }
    };
    let rows: Vec<Row> = conn
        .prepare(
            "SELECT COALESCE(m.student_id, ''), m.last_name, m.first_name, m.middle_name, m.suffix,
                    e.year_level, COALESCE(t.name, e.track, ''), e.enrolled_on,
                    (SELECT group_concat(receipt_no, ', ') FROM (
                        SELECT c.receipt_no FROM collection_receipt c
                          JOIN payment p ON p.entry_id = c.entry_id
                          LEFT JOIN promissory_note n ON n.id = p.promissory_note_id
                         WHERE (p.enrollment_id = e.id OR n.enrollment_id = e.id)
                           AND NOT EXISTS (SELECT 1 FROM journal_entry r WHERE r.reverses_entry_id = c.entry_id)
                         ORDER BY c.id)),
                    b.paid >= b.charged, COALESCE(c.name, '')
               FROM enrollment e JOIN member m ON m.id = e.member_id
               LEFT JOIN course c ON c.id = e.course_id
               LEFT JOIN track t ON t.id = e.track_id
               JOIN enrollment_balance b ON b.enrollment_id = e.id
              WHERE e.semester_id = ?1 AND (?2 IS NULL OR e.session_id = ?2) AND b.paid > 0
              ORDER BY e.year_level IS NULL, e.year_level, m.last_name COLLATE NOCASE,
                       m.first_name COLLATE NOCASE, m.id",
        )?
        .query_map(params![sem.id, session], |r| {
            let (last, first): (String, String) = (r.get(1)?, r.get(2)?);
            let (middle, suffix): (Option<String>, Option<String>) = (r.get(3)?, r.get(4)?);
            Ok(Row {
                student_id: r.get(0)?,
                name: full_name(&last, &first, middle.as_deref(), suffix.as_deref()),
                year: year_label(r.get::<_, Option<String>>(5)?.as_deref()),
                course: r.get(10)?,
                track: r.get(6)?,
                enrolled_on: r.get(7)?,
                receipts: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                status: if r.get(9)? { PAID } else { PARTLY },
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut summary: Vec<(&'static str, usize, usize)> = Vec::new();
    for r in &rows {
        if summary.last().is_none_or(|s| s.0 != r.year) {
            summary.push((r.year, 0, 0));
        }
        if let Some(s) = summary.last_mut() {
            if r.status == PARTLY {
                s.2 += 1;
            } else {
                s.1 += 1;
            }
        }
    }
    let mut courses: Vec<(String, usize, usize)> = Vec::new();
    if rows.iter().any(|r| !r.course.is_empty()) {
        let names = crate::courses::list(conn)?.into_iter().map(|c| c.name);
        for name in names.chain([String::new()]) {
            let of = |status| {
                rows.iter()
                    .filter(|r| r.course == name && r.status == status)
                    .count()
            };
            let (full, partial) = (of(PAID), of(PARTLY));
            if full + partial > 0 {
                let shown = if name.is_empty() {
                    NO_COURSE.to_owned()
                } else {
                    name
                };
                courses.push((shown, full, partial));
            }
        }
    }
    Ok(MemberList {
        organization,
        courses,
        semester: semester_label(conn, &sem)?,
        scope,
        rows,
        summary,
    })
}

/// The list as a file, handed to `save`. It takes the next member list number,
/// and the export is logged with that number and how many members it held. The
/// names are not kept a second time. If saving fails, the number stays free.
pub fn export(
    conn: &mut Connection,
    store: &Store,
    session: Option<i64>,
    format: FileKind,
    today: &str,
    save: impl FnOnce(&[u8]) -> Res<()>,
) -> Res<String> {
    let tx = conn.transaction()?;
    let list = member_list(&tx, session)?;
    if list.rows.is_empty() {
        return Err(rule("No member has enrolled here yet."));
    }
    let sem = open_semester(&tx)?;
    let number = numbering::next_number(&tx, "ML", &sem.ay_code, today)?.number;
    let bytes = match format {
        FileKind::Xlsx => xlsx(&list, &number, today)?,
        FileKind::Pdf => pdf(&tx, store, &list, &number, today)?,
    };
    audit(
        &tx,
        "export_members",
        "enrollment_session",
        session,
        None,
        Some(json!({ "number": number, "format": format, "members": list.rows.len() })),
    )?;
    save(&bytes)?;
    tx.commit()?;
    Ok(number)
}

const COLUMNS: [(&str, f64); 9] = [
    ("No.", 6.0),
    ("Student ID", 16.0),
    ("Name", 36.0),
    ("Course", 16.0),
    ("Year level", 12.0),
    ("Track", 16.0),
    ("Date enrolled", 14.0),
    ("Receipt no.", 18.0),
    ("Status", 24.0),
];

fn xlsx(list: &MemberList, number: &str, today: &str) -> Res<Vec<u8>> {
    let mut book = Workbook::new();
    let bold = Format::new().set_bold();
    let head = Format::new()
        .set_bold()
        .set_border_bottom(FormatBorder::Thin);

    let sheet = book.add_worksheet();
    sheet.set_name("Members")?;
    sheet.write_string_with_format(0, 0, &list.organization, &bold)?;
    sheet.write_string(1, 0, format!("Membership list {number}"))?;
    sheet.write_string(2, 0, format!("{}. {}", list.semester, list.scope))?;
    sheet.write_string(
        3,
        0,
        format!("Prepared {}. Generated with OrgFin", long_date(today)),
    )?;
    const TOP: u32 = 5;
    for (c, (title, width)) in (0u16..).zip(COLUMNS) {
        sheet.write_string_with_format(TOP, c, title, &head)?;
        sheet.set_column_width(c, width)?;
    }
    // Everything a person typed is written as text, so an ID keeps its
    // leading zeros and nothing can act as a formula.
    for (i, r) in (1u32..).zip(&list.rows) {
        let row = TOP + i;
        sheet.write_number(row, 0, i)?;
        for (c, text) in (1u16..).zip([
            r.student_id.as_str(),
            &r.name,
            &r.course,
            r.year,
            &r.track,
            &r.enrolled_on,
            &r.receipts,
            r.status,
        ]) {
            sheet.write_string(row, c, text)?;
        }
    }
    let last = TOP + list.rows.len() as u32;
    sheet.autofilter(TOP, 0, last, COLUMNS.len() as u16 - 1)?;
    sheet.set_freeze_panes(TOP + 1, 0)?;
    sheet.set_landscape();
    sheet.set_print_fit_to_pages(1, 0);
    sheet.set_repeat_rows(TOP, TOP)?;

    let sheet = book.add_worksheet();
    sheet.set_name("Summary")?;
    let years: Vec<_> = list
        .summary
        .iter()
        .map(|(y, full, partial)| ((*y).to_owned(), *full, *partial))
        .collect();
    let mut row = 0;
    for (what, counts) in [("Year level", &years), ("Course", &list.courses)] {
        if counts.is_empty() {
            continue;
        }
        for (c, title) in (0u16..).zip([what, "Paid in full", "Partly paid", "Total"]) {
            sheet.write_string_with_format(row, c, title, &head)?;
            sheet.set_column_width(c, 16)?;
        }
        let mut totals = (0, 0);
        for (name, full, partial) in counts {
            row += 1;
            sheet.write_string(row, 0, name)?;
            for (c, n) in (1u16..).zip([*full, *partial, full + partial]) {
                sheet.write_number(row, c, n as u32)?;
            }
            totals = (totals.0 + full, totals.1 + partial);
        }
        row += 1;
        sheet.write_string_with_format(row, 0, "Total", &bold)?;
        for (c, n) in (1u16..).zip([totals.0, totals.1, totals.0 + totals.1]) {
            sheet.write_number_with_format(row, c, n as u32, &bold)?;
        }
        row += 2;
    }
    Ok(book.save_to_buffer()?)
}

fn pdf(
    conn: &Connection,
    store: &Store,
    list: &MemberList,
    number: &str,
    today: &str,
) -> Res<Vec<u8>> {
    let treasurer: Option<(String, String)> = conn
        .query_row(
            "SELECT f.full_name, COALESCE(f.printed_title, o.short_code || ' Treasurer')
               FROM officer f JOIN semester s ON s.academic_year_id = f.academic_year_id AND s.status = 'open', org o
              WHERE f.role_key = 'treasurer'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (name, title) = treasurer.unwrap_or_default();
    let mut data = serde_json::to_value(list)?;
    data["number"] = json!(number);
    data["date"] = json!(long_date(today));
    data["treasurer"] = json!({ "name": name, "title": title });
    data["letterhead"] = full_page(conn)?;
    render::render(conn, store, "members", &data)
}
