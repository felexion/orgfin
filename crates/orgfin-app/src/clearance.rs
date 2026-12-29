// SPDX-License-Identifier: GPL-3.0-or-later
//! The clearance check: what each member still owes from any semester, and the
//! papers that come out of it. A member who owes nothing gets a Financial
//! Clearance; anyone else gets a statement of what is left.

use std::collections::HashMap;

use orgfin_db::numbering;
use rusqlite::Connection;
use rust_xlsxwriter::{Format, FormatBorder, Workbook};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{
    audit, open_semester, parse_date, rule, semester_label, term_label, total, Res,
};
use crate::documents::{self, signatory, InCharge, Issued};
use crate::enrollment::{full_name, year_label};
use crate::membership::FileKind;
use crate::notes::{full_page, person};
use crate::render;
use crate::store::Store;
use crate::text::{long_date, php};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Debt {
    /// `fee`, `fine` or `note`.
    pub kind: &'static str,
    /// Such as `Fine: 1st General Assembly`.
    pub what: String,
    /// The day of the event, or the day a note was signed.
    pub since: String,
    /// The promised date of a note.
    pub due_on: Option<String>,
    pub amount: i64,
    /// Set on the fees of a closed semester, which have no session to pay in.
    pub enrollment_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paper {
    pub document_id: i64,
    pub number: String,
    pub date: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub member_id: i64,
    pub student_id: Option<String>,
    pub name: String,
    pub year_level: Option<String>,
    pub course: Option<String>,
    /// Paid something of this semester's fees.
    pub enrolled: bool,
    pub debts: Vec<Debt>,
    pub owed: i64,
    /// The last Financial Clearance printed for them.
    pub clearance: Option<Paper>,
}

pub(crate) fn debts(conn: &Connection) -> Res<HashMap<i64, Vec<Debt>>> {
    let mut out: HashMap<i64, Vec<Debt>> = HashMap::new();
    // A balance with a note on it is listed once, as the note.
    let mut stmt = conn.prepare(
        "SELECT b.member_id, s.term, y.label, e.enrolled_on, b.charged - b.paid,
                CASE WHEN s.status = 'closed' THEN e.id END
           FROM enrollment_balance b JOIN enrollment e ON e.id = b.enrollment_id
           JOIN semester s ON s.id = b.semester_id JOIN academic_year y ON y.id = s.academic_year_id
          WHERE b.paid > 0 AND b.charged > b.paid
            AND NOT EXISTS (SELECT 1 FROM promissory_note n
                             WHERE n.enrollment_id = b.enrollment_id AND n.status = 'open')
          ORDER BY e.enrolled_on",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            Debt {
                kind: "fee",
                what: format!(
                    "Membership fees, {}, AY {}",
                    term_label(&r.get::<_, String>(1)?),
                    r.get::<_, String>(2)?
                ),
                since: r.get(3)?,
                due_on: None,
                amount: r.get(4)?,
                enrollment_id: r.get(5)?,
            },
        ))
    })? {
        let (member, debt) = row?;
        out.entry(member).or_default().push(debt);
    }
    let mut stmt = conn.prepare(
        "SELECT n.member_id, n.kind, COALESCE(d.number, n.import_reference, ''), n.issued_on, n.due_on, n.amount
           FROM promissory_note n LEFT JOIN document d ON d.id = n.document_id
          WHERE n.status = 'open' ORDER BY n.due_on, n.id",
    )?;
    for row in stmt.query_map([], |r| {
        let (kind, number): (String, String) = (r.get(1)?, r.get(2)?);
        let what = format!(
            "Promissory note {number} for {}",
            if kind == "fines" { "fines" } else { "fees" }
        );
        Ok((
            r.get::<_, i64>(0)?,
            Debt {
                kind: "note",
                what: what.replace("  ", " "),
                since: r.get(3)?,
                due_on: Some(r.get(4)?),
                amount: r.get(5)?,
                enrollment_id: None,
            },
        ))
    })? {
        let (member, debt) = row?;
        out.entry(member).or_default().push(debt);
    }
    let mut stmt = conn.prepare(
        "SELECT member_id, name, held_on, owed FROM (
             SELECT f.member_id, e.name, e.held_on, e.id AS event,
                    d.amount - (SELECT COALESCE(SUM(p.amount), 0) FROM payment p WHERE p.fine_id = f.id) AS owed
               FROM fine f JOIN fine_event e ON e.id = f.fine_event_id JOIN fine_due d ON d.fine_id = f.id
              WHERE NOT EXISTS (SELECT 1 FROM promissory_note_fine pf
                                  JOIN promissory_note n ON n.id = pf.promissory_note_id
                                 WHERE pf.fine_id = f.id AND n.status <> 'void'))
          WHERE owed > 0 ORDER BY held_on, event",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            Debt {
                kind: "fine",
                what: format!("Fine: {}", r.get::<_, String>(1)?),
                since: r.get(2)?,
                due_on: None,
                amount: r.get(3)?,
                enrollment_id: None,
            },
        ))
    })? {
        let (member, debt) = row?;
        out.entry(member).or_default().push(debt);
    }
    Ok(out)
}

/// Every member by name, with everything they still owe.
pub fn list(conn: &Connection) -> Res<Vec<Standing>> {
    let sem = open_semester(conn)?;
    let mut debts = debts(conn)?;
    let mut papers: HashMap<i64, Paper> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT json_extract(data_json, '$.memberId'), id, number, issued_on FROM document
          WHERE doc_type = 'FC' AND status = 'issued' ORDER BY id",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            Paper {
                document_id: r.get(1)?,
                number: r.get(2)?,
                date: r.get(3)?,
            },
        ))
    })? {
        let (member, paper) = row?;
        papers.insert(member, paper);
    }
    let rows = conn
        .prepare(
            "SELECT m.id, m.student_id, m.last_name, m.first_name, m.middle_name, m.suffix, m.year_level,
                    COALESCE(b.paid, 0) > 0, (SELECT name FROM course WHERE id = m.course_id)
               FROM member m LEFT JOIN enrollment_balance b ON b.member_id = m.id AND b.semester_id = ?1
              WHERE m.anonymized_at IS NULL
              ORDER BY m.last_name COLLATE NOCASE, m.first_name COLLATE NOCASE, m.id",
        )?
        .query_map([sem.id], |r| {
            let (last, first): (String, String) = (r.get(2)?, r.get(3)?);
            let (middle, suffix): (Option<String>, Option<String>) = (r.get(4)?, r.get(5)?);
            let member_id = r.get(0)?;
            let debts = debts.remove(&member_id).unwrap_or_default();
            Ok(Standing {
                member_id,
                student_id: r.get(1)?,
                name: full_name(&last, &first, middle.as_deref(), suffix.as_deref()),
                year_level: r.get(6)?,
                enrolled: r.get(7)?,
                course: r.get(8)?,
                owed: debts.iter().map(|d| d.amount).sum(),
                debts,
                clearance: papers.remove(&member_id),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn standing(conn: &Connection, member: i64) -> Res<Standing> {
    list(conn)?
        .into_iter()
        .find(|s| s.member_id == member)
        .ok_or_else(|| rule("That member does not exist."))
}

/// Prints the paper that fits: a Financial Clearance for a member who owes
/// nothing, or a Statement of Account with everything still owed.
pub fn issue(
    conn: &mut Connection,
    store: &Store,
    member: i64,
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    parse_date("The date", date)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let s = standing(&tx, member)?;
    let cleared = s.debts.is_empty();
    let doc = documents::issue(
        &tx,
        store,
        if cleared { "FC" } else { "SA" },
        &sem,
        date,
        None,
        |number| {
            let mut data = person(&tx, member)?;
            data["number"] = json!(number);
            data["date"] = json!(long_date(date));
            data["semester"] = json!(semester_label(&tx, &sem)?);
            data["debts"] = json!(s
                .debts
                .iter()
                .map(|d| paper_row(d, date))
                .collect::<Vec<_>>());
            data["owed"] = json!(php(s.owed));
            data["treasurer"] = signatory(&tx, "treasurer", &in_charge.treasurer)?;
            data["letterhead"] = full_page(&tx)?;
            Ok(data)
        },
    )?;
    audit(
        &tx,
        if cleared {
            "issue_clearance"
        } else {
            "issue_statement"
        },
        "member",
        Some(member),
        None,
        Some(json!({ "number": doc.number, "date": date, "owed": s.owed })),
    )?;
    tx.commit()?;
    Ok(doc)
}

fn paper_row(d: &Debt, today: &str) -> serde_json::Value {
    json!({
        "what": d.what,
        "since": long_date(&d.since),
        "due": match d.due_on.as_deref() {
            Some(due) if due < today => format!("{}, overdue", long_date(due)),
            Some(due) => long_date(due),
            None => String::new(),
        },
        "amount": php(d.amount),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Fees, fines and notes.
    All,
    /// Only promissory notes, to follow up.
    Notes,
}

struct Line {
    student_id: String,
    name: String,
    year: &'static str,
    course: String,
    debt: Debt,
}

/// Everyone who still owes, as a file for the President or for following up.
/// Like the member list, it takes a number but keeps no second copy of the
/// names.
pub fn export(
    conn: &mut Connection,
    store: &Store,
    scope: Scope,
    format: FileKind,
    today: &str,
    save: impl FnOnce(&[u8]) -> Res<()>,
) -> Res<String> {
    parse_date("The date", today)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let mut lines: Vec<Line> = list(&tx)?
        .into_iter()
        .flat_map(|s| {
            let year = year_label(s.year_level.as_deref());
            let (id, name) = (s.student_id.unwrap_or_default(), s.name);
            let course = s.course.unwrap_or_default();
            s.debts.into_iter().map(move |debt| Line {
                student_id: id.clone(),
                name: name.clone(),
                year,
                course: course.clone(),
                debt,
            })
        })
        .filter(|l| scope == Scope::All || l.debt.kind == "note")
        .collect();
    if lines.is_empty() {
        return Err(rule("Nobody owes anything here."));
    }
    if scope == Scope::Notes {
        // Whoever is most overdue comes first.
        lines.sort_by(|a, b| a.debt.due_on.cmp(&b.debt.due_on));
    }
    let owed = total(lines.iter().map(|l| l.debt.amount))?;
    let number = numbering::next_number(&tx, "OB", &sem.ay_code, today)?.number;
    let title = match scope {
        Scope::All => "Outstanding balances",
        Scope::Notes => "Unpaid promissory notes",
    };
    let bytes = match format {
        FileKind::Xlsx => {
            let org: String = tx.query_row("SELECT name FROM org", [], |r| r.get(0))?;
            xlsx(&lines, owed, &org, title, &number, today)?
        }
        FileKind::Pdf => {
            let rows: Vec<_> = lines
                .iter()
                .map(|l| {
                    let mut row = paper_row(&l.debt, today);
                    row["studentId"] = json!(l.student_id);
                    row["name"] = json!(l.name);
                    row["year"] = json!(l.year);
                    row["course"] = json!(l.course);
                    row
                })
                .collect();
            let data = json!({
                "number": number,
                "title": title,
                "date": long_date(today),
                "semester": semester_label(&tx, &sem)?,
                "rows": rows,
                "owed": php(owed),
                "treasurer": signatory(&tx, "treasurer", &None)?,
                "president": signatory(&tx, "president", &None)?,
                "letterhead": full_page(&tx)?,
            });
            render::render(&tx, store, "balances", &data)?
        }
    };
    audit(
        &tx,
        "export_balances",
        "semester",
        Some(sem.id),
        None,
        Some(json!({ "number": number, "scope": scope, "format": format, "lines": lines.len() })),
    )?;
    save(&bytes)?;
    tx.commit()?;
    Ok(number)
}

fn xlsx(
    lines: &[Line],
    owed: i64,
    org: &str,
    title: &str,
    number: &str,
    today: &str,
) -> Res<Vec<u8>> {
    const COLUMNS: [(&str, f64); 8] = [
        ("Student ID", 16.0),
        ("Name", 32.0),
        ("Course", 16.0),
        ("Year level", 12.0),
        ("What is owed", 48.0),
        ("Since", 14.0),
        ("Promised date", 14.0),
        ("Amount", 14.0),
    ];
    const TOP: u32 = 4;
    let mut book = Workbook::new();
    let bold = Format::new().set_bold();
    let head = Format::new()
        .set_bold()
        .set_border_bottom(FormatBorder::Thin);
    let money = Format::new().set_num_format("#,##0.00");
    let sum = Format::new().set_num_format("#,##0.00").set_bold();
    let sheet = book.add_worksheet();
    sheet.set_name("Balances")?;
    sheet.write_string_with_format(0, 0, org, &bold)?;
    sheet.write_string(1, 0, format!("{title} {number}"))?;
    sheet.write_string(
        2,
        0,
        format!("As of {}. Generated with OrgFin", long_date(today)),
    )?;
    for (c, (name, width)) in (0u16..).zip(COLUMNS) {
        sheet.write_string_with_format(TOP, c, name, &head)?;
        sheet.set_column_width(c, width)?;
    }
    for (row, l) in (TOP + 1..).zip(lines) {
        for (c, text) in (0u16..).zip([
            l.student_id.as_str(),
            &l.name,
            &l.course,
            l.year,
            &l.debt.what,
            &l.debt.since,
            l.debt.due_on.as_deref().unwrap_or_default(),
        ]) {
            sheet.write_string(row, c, text)?;
        }
        sheet.write_number_with_format(row, 7, l.debt.amount as f64 / 100.0, &money)?;
    }
    let last = TOP + lines.len() as u32;
    sheet.write_string_with_format(last + 1, 6, "Total", &bold)?;
    sheet.write_number_with_format(last + 1, 7, owed as f64 / 100.0, &sum)?;
    sheet.autofilter(TOP, 0, last, COLUMNS.len() as u16 - 1)?;
    sheet.set_freeze_panes(TOP + 1, 0)?;
    sheet.set_landscape();
    sheet.set_print_fit_to_pages(1, 0);
    sheet.set_repeat_rows(TOP, TOP)?;
    Ok(book.save_to_buffer()?)
}
