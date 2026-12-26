// SPDX-License-Identifier: GPL-3.0-or-later
//! Money deadlines, taken from the records they belong to, so they leave the
//! calendar when the record is settled. Only meetings are entered by hand.

use std::fmt::Write;

use chrono::Days;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{audit, clean, internal, open_semester, parse_date, required, rule, Res};
use crate::liquidation;
use crate::notes;
use crate::text::php;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteDue {
    pub id: i64,
    pub name: String,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deadline {
    /// Stays the same for the same record, also in an exported file.
    pub key: String,
    /// `receipts`, `report`, `notes`, `enrollment`, `deposit`, `close` or
    /// `meeting`.
    pub kind: &'static str,
    pub date: String,
    /// Names no member and no payee, so it can leave the books.
    pub title: String,
    pub detail: Option<String>,
    /// Its day has passed and it is not done.
    pub overdue: bool,
    /// The page of its record, and the record.
    pub page: &'static str,
    pub id: Option<i64>,
    /// The notes promised for this day.
    pub notes: Vec<NoteDue>,
}

/// Collections that should be in the bank. Cash waiting for a release is not
/// idle.
pub(crate) fn idle_cash(conn: &Connection) -> Res<i64> {
    let cash: i64 = conn.query_row(
        "SELECT COALESCE(SUM(balance), 0) FROM location_balance WHERE kind = 'cash_on_hand'",
        [],
        |r| r.get(0),
    )?;
    let withdrawn: i64 = crate::expenses::list_expenses(conn)?
        .iter()
        .filter(|x| x.stage == "cash_withdrawn")
        .map(|x| x.total)
        .sum();
    Ok(cash - withdrawn)
}

fn plus(date: &str, days: u64) -> Res<String> {
    Ok(parse_date("The date", date)?
        .checked_add_days(Days::new(days))
        .ok_or_else(|| internal("date out of range"))?
        .format("%Y-%m-%d")
        .to_string())
}

/// Every deadline that is not settled, and every meeting, by date.
pub fn deadlines(conn: &Connection, today: &str) -> Res<Vec<Deadline>> {
    parse_date("Today", today)?;
    let sem = open_semester(conn)?;
    let entry = |kind: &'static str, key: String, date: String, title: String| Deadline {
        overdue: date.as_str() < today,
        key,
        kind,
        date,
        title,
        detail: None,
        page: "calendar",
        id: None,
        notes: Vec::new(),
    };
    let mut out = Vec::new();

    for x in liquidation::list(conn, today)? {
        let (kind, date, title) = match x.stage.as_str() {
            "released" => (
                "receipts",
                x.receipts_due,
                format!("Receipts due: {}", x.project),
            ),
            "receipts_in" => (
                "report",
                x.report_due,
                format!("Liquidation report due: {}", x.project),
            ),
            _ => continue,
        };
        out.push(Deadline {
            detail: Some(format!(
                "{}, {} to {}",
                x.dv_number,
                php(x.released),
                x.payee
            )),
            page: "liquidation",
            id: Some(x.expense_id),
            ..entry(kind, format!("{kind}-{}", x.expense_id), date, title)
        });
    }

    // Already in the order of their dates. Many notes fall due on one day, a
    // month after an enrollment day.
    let mut days: Vec<(String, Vec<NoteDue>)> = Vec::new();
    for n in notes::book(conn)?.notes {
        if n.status != "open" {
            continue;
        }
        let note = NoteDue {
            id: n.id,
            name: n.name,
            amount: n.amount,
        };
        match days.last_mut() {
            Some((day, list)) if *day == n.due_on => list.push(note),
            _ => days.push((n.due_on, vec![note])),
        }
    }
    for (day, list) in days {
        let amount = php(list.iter().map(|n| n.amount).sum());
        let title = match list.len() {
            1 => format!("Promissory note due, {amount}"),
            n => format!("{n} promissory notes due, {amount}"),
        };
        let one = (list.len() == 1).then(|| (list[0].id, list[0].name.clone()));
        out.push(Deadline {
            detail: one.as_ref().map(|(_, name)| name.clone()),
            page: "notes",
            id: one.map(|(id, _)| id),
            notes: list,
            ..entry("notes", format!("notes-{day}"), day, title)
        });
    }

    let (enrollment_ends, ends): (Option<String>, Option<String>) = conn.query_row(
        "SELECT enrollment_ends_on, ends_on FROM semester WHERE id = ?1",
        [sem.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if let Some(day) = enrollment_ends {
        let after = plus(&day, 1)?;
        out.push(Deadline {
            overdue: false,
            page: "enrollment",
            ..entry(
                "enrollment",
                format!("enrollment-{}", sem.id),
                day,
                "Enrollment ends".into(),
            )
        });
        let idle = idle_cash(conn)?;
        if today < after.as_str() || idle > 0 {
            out.push(Deadline {
                detail: (idle > 0).then(|| format!("{} is in Cash on Hand", php(idle))),
                page: "journal",
                ..entry(
                    "deposit",
                    format!("deposit-{}", sem.id),
                    after,
                    "Deposit the enrollment collections".into(),
                )
            });
        }
    }
    if let Some(day) = ends {
        out.push(Deadline {
            page: "semesters",
            ..entry(
                "close",
                format!("close-{}", sem.id),
                day,
                "The semester ends".into(),
            )
        });
    }
    for m in meetings(conn)? {
        out.push(Deadline {
            overdue: false,
            detail: m.note,
            id: Some(m.id),
            ..entry("meeting", format!("meeting-{}", m.id), m.date, m.name)
        });
    }
    out.sort_by(|a, b| a.date.cmp(&b.date));
    Ok(out)
}

/// What falls due from today up to the sixth day after it.
pub(crate) fn this_week(all: &[Deadline], today: &str) -> Res<Vec<Deadline>> {
    let last = plus(today, 6)?;
    Ok(all
        .iter()
        .filter(|d| d.date.as_str() >= today && d.date <= last)
        .cloned()
        .collect())
}

// ---------------------------------------------------------------------------
// Meetings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    /// `None` for a new one.
    pub id: Option<i64>,
    pub name: String,
    pub date: String,
    pub note: Option<String>,
}

struct Kept {
    id: i64,
    name: String,
    date: String,
    note: Option<String>,
}

fn meetings(conn: &Connection) -> Res<Vec<Kept>> {
    Ok(conn
        .prepare("SELECT id, name, held_on, note FROM meeting ORDER BY held_on, id")?
        .query_map([], |r| {
            Ok(Kept {
                id: r.get(0)?,
                name: r.get(1)?,
                date: r.get(2)?,
                note: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?)
}

fn before(conn: &Connection, id: i64) -> Res<serde_json::Value> {
    conn.query_row(
        "SELECT name, held_on, note FROM meeting WHERE id = ?1",
        [id],
        |r| {
            Ok(json!({
                "name": r.get::<_, String>(0)?,
                "date": r.get::<_, String>(1)?,
                "note": r.get::<_, Option<String>>(2)?,
            }))
        },
    )
    .optional()?
    .ok_or_else(|| rule("That meeting is not on the calendar anymore."))
}

pub fn save_meeting(conn: &mut Connection, m: &Meeting) -> Res<i64> {
    let name = required("The name of the meeting", &m.name)?;
    parse_date("The day of the meeting", &m.date)?;
    let note = clean(&m.note);
    let tx = conn.transaction()?;
    let old = m.id.map(|id| before(&tx, id)).transpose()?;
    let id = match m.id {
        Some(id) => {
            tx.execute(
                "UPDATE meeting SET name = ?1, held_on = ?2, note = ?3 WHERE id = ?4",
                params![name, m.date, note, id],
            )?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO meeting (name, held_on, note) VALUES (?1, ?2, ?3)",
                params![name, m.date, note],
            )?;
            tx.last_insert_rowid()
        }
    };
    let new = before(&tx, id)?;
    audit(&tx, "save_meeting", "meeting", Some(id), old, Some(new))?;
    tx.commit()?;
    Ok(id)
}

pub fn remove_meeting(conn: &mut Connection, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    let old = before(&tx, id)?;
    tx.execute("DELETE FROM meeting WHERE id = ?1", [id])?;
    audit(&tx, "remove_meeting", "meeting", Some(id), Some(old), None)?;
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// The file for a phone's calendar
// ---------------------------------------------------------------------------

/// An iCalendar file (RFC 5545) of what is still ahead, each a whole day with
/// an alert at 9 in the morning of the day before. Phone calendars are often
/// copied to the internet, so it has no names and no details.
pub fn ics(conn: &Connection, today: &str) -> Res<(String, usize)> {
    let ahead: Vec<Deadline> = deadlines(conn, today)?
        .into_iter()
        .filter(|d| d.date.as_str() >= today)
        .collect();
    if ahead.is_empty() {
        return Err(rule("Nothing is ahead on the calendar."));
    }
    let org: String = conn.query_row("SELECT short_code FROM org", [], |r| r.get(0))?;
    let host: String = org
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut out = String::new();
    let mut line = |text: &str| fold(&mut out, text);
    line("BEGIN:VCALENDAR");
    line("VERSION:2.0");
    line("PRODID:-//OrgFin//Deadlines//EN");
    line("CALSCALE:GREGORIAN");
    line("METHOD:PUBLISH");
    for d in &ahead {
        let title = escape(&format!("{org}: {}", d.title));
        line("BEGIN:VEVENT");
        line(&format!("UID:{}.{host}@orgfin", d.key));
        line(&format!("DTSTAMP:{stamp}"));
        line(&format!("DTSTART;VALUE=DATE:{}", d.date.replace('-', "")));
        // The day after, which is not part of it.
        line(&format!(
            "DTEND;VALUE=DATE:{}",
            plus(&d.date, 1)?.replace('-', "")
        ));
        line(&format!("SUMMARY:{title}"));
        line("TRANSP:TRANSPARENT");
        line("BEGIN:VALARM");
        line("ACTION:DISPLAY");
        line(&format!("DESCRIPTION:{title}"));
        line("TRIGGER:-PT15H");
        line("END:VALARM");
        line("END:VEVENT");
    }
    line("END:VCALENDAR");
    Ok((out, ahead.len()))
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace(['\r', '\n'], " ")
}

/// Ends a line the way the format wants, with no more than 75 bytes on one.
fn fold(out: &mut String, text: &str) {
    let mut used = 0;
    for c in text.chars() {
        if used + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            used = 1;
        }
        used += c.len_utf8();
        let _ = out.write_char(c);
    }
    out.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_fold_and_unfold() {
        let text = format!("SUMMARY:{}", escape(&"Año, 1; ".repeat(30)));
        let mut out = String::new();
        fold(&mut out, &text);
        assert!(out.split("\r\n").all(|l| l.len() <= 75));
        assert_eq!(out.replace("\r\n ", ""), format!("{text}\r\n"));
        assert!(text.contains("Año\\, 1\\; "));
    }
}
