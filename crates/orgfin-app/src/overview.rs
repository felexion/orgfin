// SPDX-License-Identifier: GPL-3.0-or-later
//! The home screen: what each fund holds, where the cash sits, what is open.

use rusqlite::Connection;
use serde::Serialize;

use crate::common::{open_semester, Res};
use crate::expenses::{list_expenses, ExpenseRow};
use crate::text::php;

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
            "SELECT f.id, f.name, f.restricted, a.cash, a.allocated_remaining, a.unallocated
               FROM fund f JOIN fund_allocation a ON a.fund_id = f.id
              WHERE f.semester_id = ?1 ORDER BY f.sort_order, f.id",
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
            "SELECT l.id, l.name, l.kind, b.balance FROM location l JOIN location_balance b ON b.location_id = l.id
              WHERE l.active = 1 OR b.balance <> 0 ORDER BY l.sort_order, l.id",
        )?
        .query_map([], |r| {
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
    let (enrollment_ends, receipt_days): (Option<String>, i64) = conn.query_row(
        "SELECT s.enrollment_ends_on, o.receipt_due_days FROM semester s, org o WHERE s.id = ?1",
        [sem.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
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
    for x in expenses.iter().filter(|x| x.stage == "released") {
        let from = x.activity_ends_on.as_deref().or(x.released_on.as_deref());
        let Some(due) = from
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .and_then(|d| d.checked_add_signed(chrono::Duration::days(receipt_days)))
        else {
            continue;
        };
        // Receipts are kept on paper until the app can record them, so this
        // can only remind while the date is near, never say "overdue".
        let due = due.format("%Y-%m-%d").to_string();
        if today <= due.as_str() {
            reminders.push(format!(
                "Receipts for {} are due from {} by {}.",
                x.project,
                x.payee,
                crate::text::long_date(&due)
            ));
        }
    }

    let (has_opening_balances, started): (bool, bool) = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM journal_entry e JOIN journal_entry_audit a ON a.entry_id = e.id
                         WHERE e.semester_id = ?1 AND e.kind = 'opening_balance' AND a.status = 'active'),
                EXISTS (SELECT 1 FROM journal_entry e LEFT JOIN journal_entry o ON o.id = e.reverses_entry_id
                         WHERE e.semester_id = ?1 AND e.kind <> 'opening_balance'
                           AND NOT (e.kind = 'reversal' AND o.kind = 'opening_balance'))",
        [sem.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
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
