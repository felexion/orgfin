// SPDX-License-Identifier: GPL-3.0-or-later
//! The treasurer's report for a meeting: balances, collections, spending,
//! budgets, open expenses and unpaid notes, already filled in. It is read out
//! and passed around, so it never names a member who owes.

use chrono::Days;
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};

use crate::budgets::{budgets, ProjectBudget};
use crate::common::{open_semester, parse_date, required, Res};
use crate::documents::{InCharge, Issued};
use crate::expenses::list_expenses;
use crate::liquidation;
use crate::statements::{self, cash_data, fund_data, signed, statement, Period, Statement};
use crate::store::Store;
use crate::text::{long_date, php};

/// An expense that is not finished yet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenExpense {
    pub id: i64,
    pub project: String,
    pub dv_number: Option<String>,
    pub amount: i64,
    pub stage: String,
    /// When the receipts or the liquidation report are due.
    pub due: Option<String>,
    pub overdue: bool,
}

/// Unpaid promissory notes of one kind.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnpaidNotes {
    /// `fee` or `fines`.
    pub kind: String,
    pub count: i64,
    pub amount: i64,
    pub overdue: i64,
    pub overdue_amount: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    #[serde(flatten)]
    pub statement: Statement,
    /// Projects with a budget or any spending.
    pub budgets: Vec<ProjectBudget>,
    pub open: Vec<OpenExpense>,
    pub notes: Vec<UnpaidNotes>,
}

/// The days to report: from the day after the last report, or from the first
/// day of the semester's records, up to today or the day the semester closed.
pub fn since(conn: &Connection, today: &str) -> Res<Period> {
    let sem = open_semester(conn)?;
    let whole = statements::statements(conn, today)?.periods.swap_remove(0);
    let last: Option<String> = conn.query_row(
        "SELECT MAX(p.to_on) FROM period_statement p JOIN document d ON d.id = p.document_id
          WHERE p.semester_id = ?1 AND d.doc_type = 'MR' AND d.status <> 'void' AND p.to_on < ?2",
        params![sem.id, whole.to],
        |r| r.get(0),
    )?;
    let from = match last {
        Some(day) => (parse_date("The last report", &day)? + Days::new(1))
            .format("%Y-%m-%d")
            .to_string(),
        None => whole.from,
    };
    Ok(Period {
        label: "Since the last report".into(),
        from,
        to: whole.to,
    })
}

/// Balances and movements are for the days asked. Open expenses and unpaid
/// notes are as they stand now.
pub fn report(conn: &Connection, from: &str, to: &str, today: &str) -> Res<Report> {
    parse_date("Today", today)?;
    let statement = statement(conn, from, to)?;
    let due = liquidation::list(conn, today)?;
    let open = list_expenses(conn)?
        .into_iter()
        .filter(|x| x.stage != "cancelled" && x.stage != "closed")
        // An additional payment finishes with the expense it adds to.
        .filter(|x| x.kind != "supplemental" || x.released_on.is_none())
        .map(|x| {
            let l = due.iter().find(|l| l.expense_id == x.id);
            OpenExpense {
                due: l.and_then(|l| match x.stage.as_str() {
                    "released" => Some(l.receipts_due.clone()),
                    "receipts_in" => Some(l.report_due.clone()),
                    _ => None,
                }),
                overdue: l.is_some_and(|l| l.overdue),
                amount: l.map_or(x.total, |l| l.released),
                id: x.id,
                project: x.project,
                dv_number: x.dv_number,
                stage: x.stage,
            }
        })
        .collect();
    let notes = conn
        .prepare(
            "SELECT kind, COUNT(*), SUM(amount), COUNT(*) FILTER (WHERE due_on < ?1),
                    COALESCE(SUM(amount) FILTER (WHERE due_on < ?1), 0)
               FROM promissory_note WHERE status = 'open' GROUP BY kind ORDER BY kind",
        )?
        .query_map([today], |r| {
            Ok(UnpaidNotes {
                kind: r.get(0)?,
                count: r.get(1)?,
                amount: r.get(2)?,
                overdue: r.get(3)?,
                overdue_amount: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Report {
        budgets: budgets(conn, Some(to))?
            .into_iter()
            .filter(|b| b.budget != 0 || b.released != 0)
            .collect(),
        statement,
        open,
        notes,
    })
}

/// Issues the report. The same meeting and days again void the earlier paper.
#[allow(clippy::too_many_arguments)]
pub fn issue(
    conn: &mut Connection,
    store: &Store,
    meeting: &str,
    (from, to): (&str, &str),
    date: &str,
    today: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    let meeting = required("The meeting", meeting)?;
    statements::issue_with(
        conn,
        store,
        ("MR", Some(&meeting)),
        (from, to),
        date,
        in_charge,
        |tx, _| {
            let r = report(tx, from, to, today)?;
            let mut data = paper(&r);
            data["meeting"] = json!(meeting);
            data["asOf"] = json!(long_date(today));
            Ok(data)
        },
    )
}

fn stage(x: &OpenExpense) -> &'static str {
    match x.stage.as_str() {
        "proposed" => "Proposed",
        "approved" => "Approved, no DV yet",
        "dv_issued" => "DV waiting for signatures",
        "dv_signed" => "Signed, cash not released yet",
        "cash_withdrawn" => "Cash withdrawn, not released yet",
        "released" => "Released, waiting for receipts",
        "receipts_in" => "Receipts complete, no liquidation report yet",
        _ => "Liquidation report waiting for adoption",
    }
}

pub(crate) fn budget_data(rows: &[ProjectBudget]) -> Value {
    let sum = |f: fn(&ProjectBudget) -> i64| signed(rows.iter().map(f).sum());
    json!({
        "rows": rows.iter().map(|b| json!({
            "name": b.name,
            "added": !b.planned && b.kind == "activity",
            "budget": signed(b.budget),
            "released": signed(b.released),
            "returned": signed(b.returned),
            "liquidated": signed(b.liquidated),
            "left": signed(b.left),
            "over": b.overspent(),
        })).collect::<Vec<_>>(),
        "total": {
            "budget": sum(|b| b.budget),
            "released": sum(|b| b.released),
            "returned": sum(|b| b.returned),
            "liquidated": sum(|b| b.liquidated),
            "left": sum(|b| b.left),
        },
    })
}

fn paper(r: &Report) -> Value {
    json!({
        "cash": cash_data(&r.statement.cash),
        "funds": fund_data(&r.statement.funds),
        "budgets": budget_data(&r.budgets),
        // "Added later" says something only beside a plan.
        "plan": r.budgets.iter().any(|b| b.planned && b.kind == "activity"),
        "open": r.open.iter().map(|x| json!({
            "project": x.project,
            "number": x.dv_number,
            "amount": php(x.amount),
            "stage": stage(x),
            "due": x.due.as_deref().map(long_date),
            "overdue": x.overdue,
        })).collect::<Vec<_>>(),
        "notes": r.notes.iter().map(|n| json!({
            "kind": n.kind,
            "count": n.count,
            "amount": php(n.amount),
            "overdue": n.overdue,
            "overdueAmount": php(n.overdue_amount),
        })).collect::<Vec<_>>(),
        "notesTotal": php(r.notes.iter().map(|n| n.amount).sum()),
    })
}
