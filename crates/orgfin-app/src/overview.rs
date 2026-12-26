// SPDX-License-Identifier: GPL-3.0-or-later
//! The home screen: what each fund holds, where the cash sits, what is open.

use rusqlite::Connection;
use serde::Serialize;

use crate::common::{open_semester, Res};
use crate::expenses::{list_expenses, ExpenseRow};
use crate::liquidation;
use crate::petty;
use crate::text::{long_date, php};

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
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub funds: Vec<FundRow>,
    pub locations: Vec<LocationRow>,
    pub total: i64,
    /// Expenses still moving toward release.
    pub open_expenses: Vec<ExpenseRow>,
    pub reminders: Vec<String>,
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
    let enrollment_ends: Option<String> = conn.query_row(
        "SELECT enrollment_ends_on FROM semester WHERE id = ?1",
        [sem.id],
        |r| r.get(0),
    )?;
    // Cash waiting for a release is not idle.
    let withdrawn: i64 = expenses
        .iter()
        .filter(|x| x.stage == "cash_withdrawn")
        .map(|x| x.total)
        .sum();
    let idle = locations
        .iter()
        .filter(|l| l.kind == "cash_on_hand")
        .map(|l| l.balance)
        .sum::<i64>()
        - withdrawn;
    if idle > 0 && enrollment_ends.is_some_and(|d| today > d.as_str()) {
        reminders.push(format!(
            "Enrollment has ended and {} is still in Cash on Hand. Deposit it in the bank.",
            php(idle)
        ));
    }
    for x in liquidation::list(conn, today)? {
        let (what, due) = match x.stage.as_str() {
            "released" => (
                format!("Receipts for {} from {}", x.project, x.payee),
                &x.receipts_due,
            ),
            "receipts_in" => (
                format!("The liquidation report for {}", x.project),
                &x.report_due,
            ),
            _ => continue,
        };
        let verb = match (x.stage.as_str(), x.overdue) {
            ("released", true) => "were due on",
            ("released", false) => "are due by",
            (_, true) => "was due on",
            (_, false) => "is due by",
        };
        let late = if x.overdue { " This is overdue." } else { "" };
        reminders.push(format!("{what} {verb} {}.{late}", long_date(due)));
    }

    let box_ = petty::state(conn)?;
    if box_.refill {
        reminders.push(format!(
            "Petty Cash has {} left to spend. Refill it by resolution.",
            php(box_.budget)
        ));
    }

    reminders.extend(crate::booklets::reminder(conn)?);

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
    if crate::semesters::viewed(conn)?.is_some() {
        reminders.clear();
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
        can_open_balances: !started,
        has_opening_balances,
    })
}
