// SPDX-License-Identifier: GPL-3.0-or-later
//! The home screen: what each fund holds, where the cash sits, what is open.

use rusqlite::Connection;
use serde::Serialize;

use crate::calendar::{self, Deadline};
use crate::common::{open_semester, Res};
use crate::expenses::{list_expenses, ExpenseRow};
use crate::petty;
use crate::text::{long_date, php};
use crate::{backup, booklets, turnover};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundRow {
    pub id: i64,
    pub name: String,
    pub restricted: bool,
    pub cash: i64,
    pub allocated: i64,
    pub unallocated: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationRow {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub balance: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reminder {
    pub text: String,
    /// The page of its record, and the record.
    pub page: &'static str,
    pub id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub funds: Vec<FundRow>,
    pub locations: Vec<LocationRow>,
    pub total: i64,
    /// Expenses still moving toward release.
    pub open_expenses: Vec<ExpenseRow>,
    /// What wants attention now.
    pub reminders: Vec<Reminder>,
    /// What falls due in the next seven days.
    pub week: Vec<Deadline>,
    /// Opening balances can still be entered.
    pub can_open_balances: bool,
    pub has_opening_balances: bool,
}

/// `today` is the treasurer's local date.
pub fn overview(conn: &Connection, today: &str) -> Res<Overview> {
    let sem = open_semester(conn)?;
    let funds: Vec<FundRow> = conn
        .prepare(
            // A closed semester shows what it held before its leftovers moved on.
            "SELECT id, name, restricted, cash + moved, allocated, cash + moved - allocated FROM (
                 SELECT f.id, f.name, f.restricted, f.sort_order, a.cash, a.allocated_remaining AS allocated,
                        (SELECT -COALESCE(SUM(l.amount), 0)
                           FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
                          WHERE l.fund_id = f.id AND e.semester_id = f.semester_id
                            AND e.kind IN ('semester_close', 'turnover')) AS moved
                   FROM fund f JOIN fund_allocation a ON a.fund_id = f.id
                  WHERE f.semester_id = ?1)
              ORDER BY sort_order, id",
        )?
        .query_map([sem.id], |r| {
            Ok(FundRow {
                id: r.get(0)?,
                name: r.get(1)?,
                restricted: r.get(2)?,
                cash: r.get(3)?,
                allocated: r.get(4)?,
                unallocated: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let locations: Vec<LocationRow> = conn
        .prepare(
            // Up to the end of this semester.
            "SELECT id, name, kind, balance FROM (
                 SELECT l.id, l.name, l.kind, l.active, l.sort_order,
                        (SELECT COALESCE(SUM(j.amount), 0) FROM journal_line j
                           JOIN journal_entry e ON e.id = j.entry_id JOIN semester s ON s.id = e.semester_id
                          WHERE j.location_id = l.id
                            AND s.starts_on <= (SELECT starts_on FROM semester WHERE id = ?1)) AS balance
                   FROM location l)
              WHERE active = 1 OR balance <> 0 ORDER BY sort_order, id",
        )?
        .query_map([sem.id], |r| {
            Ok(LocationRow {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                balance: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let expenses = list_expenses(conn)?;

    let mut reminders = Vec::new();
    let mut remind = |page: &'static str, id: Option<i64>, text: String| {
        reminders.push(Reminder { text, page, id });
    };
    let all = calendar::deadlines(conn, today)?;
    for d in all.iter().filter(|d| d.overdue) {
        let day = long_date(&d.date);
        let text = match (d.kind, d.notes.as_slice()) {
            // Said below, from the first day.
            ("deposit", _) => continue,
            // Together below.
            ("notes", _) => continue,
            ("close", _) => format!(
                "The semester was planned to end on {day}. End it when everything is recorded."
            ),
            ("report", _) => format!("{} was due on {day}. This is overdue.", who(d)),
            _ => format!("{} were due on {day}. This is overdue.", who(d)),
        };
        remind(d.page, d.id, text);
    }
    let late: Vec<_> = all
        .iter()
        .filter(|d| d.kind == "notes" && d.overdue)
        .flat_map(|d| d.notes.iter().map(move |n| (n, &d.date)))
        .collect();
    match late.as_slice() {
        [] => {}
        [(n, day)] => remind(
            "notes",
            Some(n.id),
            format!(
                "The promissory note of {} was due on {}, {}. This is overdue.",
                n.name,
                long_date(day),
                php(n.amount)
            ),
        ),
        many => remind(
            "notes",
            None,
            format!(
                "{} promissory notes are overdue, {} in all.",
                many.len(),
                php(many.iter().map(|(n, _)| n.amount).sum())
            ),
        ),
    }
    let enrollment_ended: bool = conn.query_row(
        "SELECT COALESCE(enrollment_ends_on < ?2, 0) FROM semester WHERE id = ?1",
        rusqlite::params![sem.id, today],
        |r| r.get(0),
    )?;
    let idle = calendar::idle_cash(conn)?;
    if idle > 0 && enrollment_ended {
        remind(
            "journal",
            None,
            format!(
                "Enrollment has ended and {} is still in Cash on Hand. Deposit it in the bank.",
                php(idle)
            ),
        );
    }

    let box_ = petty::state(conn)?;
    if box_.refill {
        remind(
            "petty",
            None,
            format!(
                "Petty Cash has {} left to spend. Refill it by resolution.",
                php(box_.budget)
            ),
        );
    }
    if let Some(text) = booklets::reminder(conn)? {
        remind("booklets", None, text);
    }
    for text in backup::reminders(conn, today)? {
        remind("backup", None, text);
    }
    if turnover::handover(conn)?
        .is_some_and(|h| h.finished_on.is_none() && !(h.passphrase && h.sign_in && h.backup))
    {
        remind(
            "semesters",
            None,
            "The turnover is not finished. The new Treasurer still needs their own sign-in, passphrase or backup."
                .into(),
        );
    }

    let (has_opening_balances, started): (bool, bool) = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM journal_entry e JOIN journal_entry_audit a ON a.entry_id = e.id
                         WHERE e.semester_id = ?1 AND e.kind = 'opening_balance' AND a.status = 'active'),
                EXISTS (SELECT 1 FROM journal_entry e LEFT JOIN journal_entry o ON o.id = e.reverses_entry_id
                         WHERE e.semester_id = ?1 AND e.kind <> 'opening_balance'
                           AND NOT (e.kind = 'reversal' AND o.kind = 'opening_balance'))
                 OR EXISTS (SELECT 1 FROM semester WHERE status = 'closed')",
        [sem.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut week = calendar::this_week(&all, today)?;
    if crate::semesters::viewed(conn)?.is_some() {
        reminders.clear();
        week.clear();
    }
    Ok(Overview {
        total: locations.iter().map(|l| l.balance).sum(),
        funds,
        locations,
        open_expenses: expenses
            .into_iter()
            .filter(|x| {
                [
                    "proposed",
                    "approved",
                    "dv_issued",
                    "dv_signed",
                    "cash_withdrawn",
                ]
                .contains(&x.stage.as_str())
            })
            .collect(),
        reminders,
        week,
        can_open_balances: !started,
        has_opening_balances,
    })
}

/// The deadline's title without "due", for a sentence.
fn who(d: &Deadline) -> String {
    d.title.replacen(" due: ", " for ", 1)
}
