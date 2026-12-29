// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading the promissory notes an organization kept in Excel, one row per
//! note, with whatever columns it has.
//!
//! [`preview`] reads the file and writes nothing. [`import`] reads the same
//! file again and records the unpaid notes the treasurer confirmed. Paid notes
//! are left out: their money is already in the opening balances.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use calamine::{Data, DataType, Range, Reader};
use chrono::NaiveDate;
use orgfin_db::postings::{self, OldNote};
use orgfin_db::rules;
use rusqlite::{params, Connection, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{audit, now, open_semester, rule, Res};
use crate::courses::{self, Course};
use crate::fines::member_name;
use crate::notes::policy;
use crate::text::{long_date, php};
use crate::workbook::{
    amount, column_label, members, name_key, open, squash, text, unreadable, Cell, Column, Members,
};

/// Which column holds what.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fields {
    /// The whole name, or the last name when `first_name` is set.
    pub name: Option<u32>,
    pub first_name: Option<u32>,
    pub student_id: Option<u32>,
    /// `2 BSIT`, or only the year.
    pub year: Option<u32>,
    pub reference: Option<u32>,
    pub issued: Option<u32>,
    pub due: Option<u32>,
    pub fee: Option<u32>,
    pub shirt: Option<u32>,
    pub fines: Option<u32>,
    /// What is still unpaid.
    pub balance: Option<u32>,
    pub total_paid: Option<u32>,
    /// Filled in once the note was paid.
    pub paid_on: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotesLayout {
    pub sheet: Option<String>,
    pub fields: Fields,
    /// The columns are the treasurer's choice, so none is guessed.
    pub chosen: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OldRow {
    /// As numbered in Excel.
    pub row: u32,
    pub reference: String,
    pub name: String,
    pub student_id: String,
    pub year: String,
    pub member_id: Option<i64>,
    /// `id` or `name`.
    pub matched_by: Option<&'static str>,
    pub issued_on: Option<String>,
    pub due_on: Option<String>,
    pub fee: i64,
    pub shirt: i64,
    pub fines: i64,
    pub amount: i64,
    /// `ready`, `paid`, `known` when it was imported before, or `unreadable`.
    pub state: &'static str,
    /// What to check, or why it can't be imported.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesPreview {
    pub hash: String,
    pub sheets: Vec<String>,
    pub layout: NotesLayout,
    pub columns: Vec<Column>,
    pub rows: Vec<OldRow>,
}

/// A row that names its columns has at least this many known words.
const HEAD_WORDS: usize = 2;

fn known_title(title: &str) -> bool {
    let t = title.to_lowercase();
    [
        "name",
        "promis",
        "balance",
        "reference",
        "date",
        "fine",
        "fee",
        "shirt",
        "paid",
        "receivable",
        "year",
        "student",
        "amount",
        "due",
    ]
    .iter()
    .any(|w| t.contains(w))
}

fn head_row(range: &Range<Data>) -> Option<u32> {
    let (start, end) = (range.start()?, range.end()?);
    let words = |row: u32| {
        (start.1..=end.1)
            .filter(|&c| known_title(&text(range, row, c)))
            .count()
    };
    (start.0..=end.0.min(start.0 + 30))
        .map(|r| (words(r), r))
        .filter(|(n, _)| *n >= HEAD_WORDS)
        .max_by_key(|&(n, r)| (n, std::cmp::Reverse(r)))
        .map(|(_, r)| r)
}

fn guess(titles: &[(u32, String)]) -> Fields {
    let mut used: HashSet<u32> = HashSet::new();
    let mut find = |fits: &dyn Fn(&str) -> bool| {
        let found = titles
            .iter()
            .find(|(c, t)| !used.contains(c) && fits(t))
            .map(|(c, _)| *c)?;
        used.insert(found);
        Some(found)
    };
    let has = |words: &'static [&'static str]| move |t: &str| words.iter().any(|w| t.contains(w));
    // The most particular titles first, since each column is used once.
    Fields {
        paid_on: find(&|t| t.contains("date") && t.contains("paid")),
        total_paid: find(&has(&["total paid", "amount paid"])),
        due: find(&has(&["promised", "due"])),
        balance: find(&has(&["unpaid", "balance"])),
        reference: find(&|t| t.contains("promis") || t == "pn no." || t == "pn no"),
        student_id: find(&has(&["student id", "id no", "id number", "student no"])),
        first_name: find(&has(&["first name", "given name"])),
        name: find(&has(&["name", "student", "member"])),
        year: find(&has(&["year"])),
        fines: find(&has(&["fine"])),
        shirt: find(&|t| t.contains("shirt") && !t.contains("with")),
        fee: find(&has(&["fee"])),
        issued: find(&has(&["date", "issued"])),
    }
}

/// A cell as a date: a real one, or text in a common order. A date with
/// slashes is read month first.
fn date(range: &Range<Data>, row: u32, col: u32) -> Result<Option<NaiveDate>, String> {
    let shown = text(range, row, col);
    if shown.is_empty() {
        return Ok(None);
    }
    let cell = range.get_value((row, col));
    if let Some(d) = cell.filter(|c| c.is_datetime()).and_then(DataType::as_date) {
        return Ok(Some(d));
    }
    const FORMATS: [&str; 9] = [
        "%Y-%m-%d",
        "%m/%d/%Y",
        "%m/%d/%y",
        "%m-%d-%Y",
        "%B %d, %Y",
        "%b %d, %Y",
        "%b. %d, %Y",
        "%d %B %Y",
        "%d-%b-%y",
    ];
    let plain = shown.trim_end_matches('.');
    FORMATS
        .iter()
        // Four-digit years only where the format says so: 2025 is not year 20.
        .filter_map(|f| NaiveDate::parse_from_str(plain, f).ok())
        .find(|d| (2000..2100).contains(&chrono::Datelike::year(d)))
        .map(Some)
        .ok_or_else(|| format!("\"{shown}\" is not a date that can be read"))
}

struct Parsed {
    hash: String,
    sheets: Vec<String>,
    layout: NotesLayout,
    columns: Vec<Column>,
    rows: Vec<OldRow>,
}

fn parse(conn: &Connection, path: &Path, wanted: &NotesLayout) -> Res<Parsed> {
    let members = members(conn)?;
    let term = policy(conn)?.term_months;
    let (hash, mut book) = open(path)?;
    let sheets = book.sheet_names();
    let tried: Vec<String> = match &wanted.sheet {
        Some(s) => vec![s.clone()],
        None => sheets.clone(),
    };
    for sheet in tried {
        let range = book.worksheet_range(&sheet).map_err(unreadable)?;
        let Some(head) = head_row(&range) else {
            continue;
        };
        let (first, last) = (
            range.start().map_or(0, |s| s.1),
            range.end().map_or(0, |e| e.1),
        );
        let titles: Vec<(u32, String)> = (first..=last)
            .map(|c| (c, text(&range, head, c).to_lowercase()))
            .filter(|(_, t)| !t.is_empty())
            .collect();
        let fields = if wanted.chosen {
            wanted.fields.clone()
        } else {
            guess(&titles)
        };
        let end = range.end().map_or(head, |e| e.0);
        let mut rows: Vec<OldRow> = (head + 1..=end)
            .filter_map(|r| read_row(&range, r, &fields, &members, term))
            .collect();
        mark_known(conn, &mut rows)?;
        return Ok(Parsed {
            hash,
            sheets,
            columns: titles
                .iter()
                .map(|(c, _)| Column {
                    index: *c,
                    label: column_label(*c, &text(&range, head, *c)),
                })
                .collect(),
            layout: NotesLayout {
                sheet: Some(sheet),
                fields,
                chosen: wanted.chosen,
            },
            rows,
        });
    }
    Err(rule(
        "No list of promissory notes was found. The sheet needs a row of titles, such as Name, Unpaid Balance and Promised Date.",
    ))
}

fn read_row(
    range: &Range<Data>,
    r: u32,
    f: &Fields,
    members: &Members,
    term: i64,
) -> Option<OldRow> {
    let get = |c: Option<u32>| c.map_or(String::new(), |c| text(range, r, c));
    let name = match (get(f.name), get(f.first_name)) {
        (last, first) if first.is_empty() => last,
        (last, first) if last.is_empty() => first,
        (last, first) => format!("{last}, {first}"),
    };
    let student_id = get(f.student_id);
    // Totals and blank lines name nobody.
    if (name.is_empty() && student_id.is_empty())
        || ["total", "grandtotal", "subtotal"].contains(&squash(&name).as_str())
    {
        return None;
    }
    let mut notes = Vec::new();
    let mut bad = false;
    let mut money = |c: Option<u32>, what: &str, notes: &mut Vec<String>| match c
        .map_or(Cell::Blank, |c| amount(range, r, c))
    {
        Cell::Blank => None,
        Cell::Amount(n) => Some(n),
        // A dash is how many sheets write nothing.
        Cell::Unreadable(t) if t.chars().all(|c| "-–—".contains(c)) => None,
        Cell::Unreadable(t) => {
            notes.push(format!("{what}: \"{t}\" is not an amount"));
            bad = true;
            None
        }
    };
    let parts = [
        money(f.fee, "Fee", &mut notes).unwrap_or(0),
        money(f.shirt, "Shirt", &mut notes).unwrap_or(0),
        money(f.fines, "Fines", &mut notes).unwrap_or(0),
    ];
    let listed: i64 = parts.iter().sum();
    let balance = money(f.balance, "Balance", &mut notes);
    let paid = money(f.total_paid, "Total paid", &mut notes).unwrap_or(0);
    let owed = balance.unwrap_or(listed - paid).max(0);
    let day = |c: Option<u32>, what: &str, notes: &mut Vec<String>| match c
        .map_or(Ok(None), |c| date(range, r, c))
    {
        Ok(d) => d,
        Err(why) => {
            notes.push(format!("{what}: {why}"));
            None
        }
    };
    let issued = day(f.issued, "Date", &mut notes);
    let due = day(f.due, "Promised date", &mut notes);
    let paid_on = get(f.paid_on);
    let settled = owed == 0 || !paid_on.is_empty();
    // One of the two dates is enough to work out the other.
    let months = chrono::Months::new(u32::try_from(term).unwrap_or(1));
    let (issued, due) = match (issued, due) {
        (Some(i), None) => {
            let due = i.checked_add_months(months);
            if let (Some(d), false) = (due, settled) {
                notes.push(format!(
                    "No promised date, so it is set to {}",
                    long_date(&d.to_string())
                ));
            }
            (Some(i), due)
        }
        (None, Some(d)) => (d.checked_sub_months(months), Some(d)),
        both => both,
    };
    let split = if listed == 0 {
        if !settled {
            notes.push("No fee, shirt or fines amount, so all of it counts as a fee".into());
        }
        vec![owed, 0, 0]
    } else if listed == owed {
        parts.to_vec()
    } else {
        if !settled {
            notes.push(format!(
                "The parts add up to {}, so the unpaid {} is divided in proportion",
                php(listed),
                php(owed)
            ));
        }
        rules::pro_rata(owed, &parts).unwrap_or_else(|| vec![owed, 0, 0])
    };
    let state = if bad {
        "unreadable"
    } else if settled {
        "paid"
    } else {
        match (issued, due) {
            (Some(i), Some(d)) if d >= i => "ready",
            (Some(_), Some(_)) => {
                notes.push("The promised date is before the note's date".into());
                "unreadable"
            }
            _ => {
                notes.push("It has no date".into());
                "unreadable"
            }
        }
    };
    let found = members.find(&student_id, &name);
    Some(OldRow {
        row: r + 1,
        reference: get(f.reference),
        name,
        student_id,
        year: get(f.year),
        member_id: found.map(|m| m.0),
        matched_by: found.map(|m| m.1),
        issued_on: issued.map(|d| d.to_string()),
        due_on: due.map(|d| d.to_string()),
        fee: split[0],
        shirt: split[1],
        fines: split[2],
        amount: owed,
        state,
        notes,
    })
}

/// Marks what an earlier import already brought in: same person, amount, date
/// and number.
fn mark_known(conn: &Connection, rows: &mut [OldRow]) -> Res<()> {
    let mut known: HashMap<(String, i64, String, String), usize> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT m.last_name || ' ' || m.first_name, n.amount, n.issued_on, COALESCE(n.import_reference, '')
           FROM promissory_note n JOIN member m ON m.id = n.member_id
          WHERE n.imported = 1 AND n.status <> 'void'",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    })? {
        let (name, amount, issued, reference) = row?;
        *known
            .entry((name_key(&name), amount, issued, reference))
            .or_default() += 1;
    }
    for r in rows.iter_mut().filter(|r| r.state == "ready") {
        // By the member it matches, whose name may be written differently.
        let name = match r.member_id {
            Some(m) => conn.query_row(
                "SELECT last_name || ' ' || first_name FROM member WHERE id = ?1",
                [m],
                |x| x.get(0),
            )?,
            None => r.name.clone(),
        };
        let key = (
            name_key(&name),
            r.amount,
            r.issued_on.clone().unwrap_or_default(),
            r.reference.clone(),
        );
        if let Some(n) = known.get_mut(&key).filter(|n| **n > 0) {
            *n -= 1;
            r.state = "known";
        }
    }
    Ok(())
}

pub fn preview(conn: &Connection, path: &Path, layout: &NotesLayout) -> Res<NotesPreview> {
    let p = parse(conn, path, layout)?;
    Ok(NotesPreview {
        hash: p.hash,
        sheets: p.sheets,
        layout: p.layout,
        columns: p.columns,
        rows: p.rows,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesImport {
    pub hash: String,
    pub layout: NotesLayout,
    /// Excel row and its member. `None` adds the person as a new member. Rows
    /// not listed are left out.
    pub rows: Vec<(u32, Option<i64>)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesImported {
    pub notes: usize,
    pub new_members: usize,
    pub total: i64,
}

pub fn import(conn: &mut Connection, path: &Path, input: &NotesImport) -> Res<NotesImported> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let p = parse(&tx, path, &input.layout)?;
    if p.hash != input.hash {
        return Err(rule(
            "The file changed since you looked at it. Choose it again.",
        ));
    }
    if input.rows.is_empty() {
        return Err(rule("Choose at least one note."));
    }
    let courses = courses::list(&tx)?;
    let rows: HashMap<u32, &OldRow> = p.rows.iter().map(|r| (r.row, r)).collect();
    let mut seen = HashSet::new();
    // Two notes of one new person make one member.
    let mut added: HashMap<String, i64> = HashMap::new();
    let mut total = 0;
    for &(row, member) in &input.rows {
        let r = rows
            .get(&row)
            .filter(|r| r.state == "ready" && seen.insert(row))
            .ok_or_else(|| rule(format!("Row {row} can't be imported.")))?;
        let member = match member {
            Some(m) => {
                member_name(&tx, m)?;
                if let (_, Some(course)) = split_year(&r.year) {
                    courses::fill(&tx, &courses, m, &course)?;
                }
                m
            }
            None => {
                let key = format!("{} {}", squash(&r.student_id), name_key(&r.name));
                match added.get(&key) {
                    Some(m) => *m,
                    None => {
                        let m = add_member(&tx, &courses, r)?;
                        added.insert(key, m);
                        m
                    }
                }
            }
        };
        postings::import_note(
            &tx,
            &OldNote {
                member_id: member,
                semester_id: sem.id,
                fee: r.fee,
                shirt: r.shirt,
                fines: r.fines,
                issued_on: r.issued_on.as_deref().unwrap_or_default(),
                due_on: r.due_on.as_deref().unwrap_or_default(),
                reference: Some(r.reference.as_str()).filter(|t| !t.is_empty()),
            },
            &now(),
        )?;
        total += r.amount;
    }
    let out = NotesImported {
        notes: input.rows.len(),
        new_members: added.len(),
        total,
    };
    audit(
        &tx,
        "import_notes",
        "semester",
        Some(sem.id),
        None,
        Some(json!({ "sha256": input.hash, "result": out })),
    )?;
    tx.commit()?;
    Ok(out)
}

/// `Cruz, Ana` or `Ana Cruz` to a last and a first name.
fn split_name(name: &str) -> Option<(String, String)> {
    let (last, first) = match name.split_once(',') {
        Some((last, first)) => (last, first),
        None => {
            let (first, last) = name.trim().rsplit_once(' ')?;
            (last, first)
        }
    };
    let (last, first) = (last.trim(), first.trim());
    (!last.is_empty() && !first.is_empty()).then(|| (last.to_owned(), first.to_owned()))
}

/// `2 BSIT` or `BSIT 2A` to the year level and the course.
pub(crate) fn split_year(text: &str) -> (Option<String>, Option<String>) {
    let level = text.chars().find(|c| ('1'..='4').contains(c));
    let course = text
        .split_whitespace()
        .filter(|w| !w.chars().any(|c| c.is_ascii_digit()) && !w.eq_ignore_ascii_case("year"))
        .collect::<Vec<_>>()
        .join(" ");
    (
        level.map(String::from),
        Some(course).filter(|t| !t.is_empty()),
    )
}

fn add_member(tx: &Transaction, courses: &[Course], r: &OldRow) -> Res<i64> {
    let (last, first) = split_name(&r.name).ok_or_else(|| {
        rule(format!(
            "Row {} has no full name. Add the student on the Members page, then choose them here.",
            r.row
        ))
    })?;
    let id = Some(r.student_id.as_str()).filter(|t| !t.is_empty());
    let taken: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM member WHERE student_id = ?1 COLLATE NOCASE)",
        [id],
        |x| x.get(0),
    )?;
    if taken {
        return Err(rule(format!(
            "Row {}: student ID {} already belongs to another member.",
            r.row, r.student_id
        )));
    }
    let (level, text) = split_year(&r.year);
    // A course that is not on the list stays as text, for the treasurer to
    // match in Settings.
    let (course, track, text) = match text.as_deref().and_then(|t| courses::read(courses, t)) {
        Some((course, track)) => (Some(course), track, None),
        None => (courses::only(tx)?, None, text),
    };
    tx.execute(
        "INSERT INTO member (student_id, last_name, first_name, year_level, course_id, track_id, track, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, last, first, level, course, track, text, now()],
    )?;
    let member = tx.last_insert_rowid();
    audit(tx, "save_member", "member", Some(member), None, None)?;
    Ok(member)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_years_are_taken_apart() {
        let pair = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(split_name("Dela Cruz, Ana"), pair("Dela Cruz", "Ana"));
        assert_eq!(split_name("Ana Maria Cruz"), pair("Cruz", "Ana Maria"));
        assert_eq!(split_name("Cruz"), None);
        let year = |t: &str| split_year(t);
        assert_eq!(year("2 BSIT"), (Some("2".into()), Some("BSIT".into())));
        assert_eq!(year("BSIT 3A"), (Some("3".into()), Some("BSIT".into())));
        assert_eq!(year(""), (None, None));
    }

    #[test]
    fn columns_are_found_by_their_titles() {
        let titles: Vec<(u32, String)> = [
            "No.",
            "Promissory Reference",
            "Date",
            "Date Paid",
            "OR Reference",
            "Receivables",
            "Unpaid Balance",
            "Name of Enrolee",
            "Year and Course",
            "Enrollment Fee",
            "Department Shirt",
            "With or without shirt",
            "Fines",
            "Promised Date",
            "Total Paid",
        ]
        .iter()
        .zip(0..)
        .map(|(t, i)| (i, t.to_lowercase()))
        .collect();
        let f = guess(&titles);
        assert_eq!(
            [f.reference, f.issued, f.paid_on, f.balance, f.name, f.year],
            [Some(1), Some(2), Some(3), Some(6), Some(7), Some(8)]
        );
        assert_eq!(
            [f.fee, f.shirt, f.fines, f.due, f.total_paid],
            [Some(9), Some(10), Some(12), Some(13), Some(14)]
        );
        assert_eq!((f.student_id, f.first_name), (None, None));
    }
}
