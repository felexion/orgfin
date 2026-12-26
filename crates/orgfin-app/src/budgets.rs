// SPDX-License-Identifier: GPL-3.0-or-later
//! Budget against actual: what each project was given, and what became of it.

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::common::{open_semester, Res};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBudget {
    pub id: i64,
    pub name: String,
    pub committee: Option<String>,
    /// `activity` or `petty_cash`.
    pub kind: String,
    /// On the development plan, or added later.
    pub planned: bool,
    /// Set aside by the plan and by resolutions. What went back to its fund
    /// when an expense closed is still counted here.
    pub budget: i64,
    pub released: i64,
    pub returned: i64,
    /// Receipts under an issued liquidation report, or on a petty cash voucher.
    pub liquidated: i64,
    /// The budget less what was spent. Below zero when overspent.
    pub left: i64,
    /// What of it is still set aside. The rest is back in its fund.
    pub set_aside: i64,
}

impl ProjectBudget {
    pub fn overspent(&self) -> bool {
        self.left < 0
    }
}

/// Every project of the semester, as recorded up to and including a day.
/// Committees come in the plan's order, and projects without one last.
pub fn budgets(conn: &Connection, up_to: Option<&str>) -> Res<Vec<ProjectBudget>> {
    let sem = open_semester(conn)?;
    let day = up_to.unwrap_or("9999-12-31");
    let rows = conn
        .prepare(
            "WITH moved AS (
                 -- An entry that undoes another one counts against its kind.
                 SELECT j.project_id, COALESCE(o.kind, e.kind) AS kind,
                        (SELECT COALESCE(SUM(l.amount), 0) FROM journal_line l
                          WHERE l.entry_id = e.id AND l.fund_id IS NOT NULL) AS amount
                   FROM journal_entry e JOIN journal_entry_project j ON j.entry_id = e.id
                   LEFT JOIN journal_entry o ON o.id = e.reverses_entry_id
                  WHERE e.entry_date <= ?2),
             given AS (
                 SELECT l.project_id, l.amount, COALESCE(o.kind, a.kind) = 'closeout' AS closeout
                   FROM allocation_line l JOIN allocation_entry a ON a.id = l.entry_id
                   LEFT JOIN allocation_entry o ON o.id = a.reverses_id
                  WHERE a.entry_date <= ?2),
             receipts AS (
                 SELECT x.project_id, r.amount FROM expense_receipt r
                   JOIN expense x ON x.id = r.expense_id JOIN document d ON d.id = x.lr_document_id
                  WHERE d.issued_on <= ?2 AND x.cancelled_on IS NULL)
             SELECT p.id, p.name, c.name, p.kind, p.planned,
                    (SELECT COALESCE(SUM(amount), 0) FROM given WHERE project_id = p.id AND NOT closeout),
                    (SELECT COALESCE(SUM(amount), 0) FROM given WHERE project_id = p.id),
                    -(SELECT COALESCE(SUM(amount), 0) FROM moved
                       WHERE project_id = p.id AND kind <> 'cash_return'),
                    (SELECT COALESCE(SUM(amount), 0) FROM moved
                      WHERE project_id = p.id AND kind = 'cash_return'),
                    (SELECT COALESCE(SUM(amount), 0) FROM receipts WHERE project_id = p.id)
               FROM project p LEFT JOIN committee c ON c.id = p.committee_id
              WHERE p.semester_id = ?1
              ORDER BY p.kind = 'petty_cash', c.id IS NULL, c.sort_order, c.id, NOT p.planned, p.id",
        )?
        .query_map(params![sem.id, day], |r| {
            let kind: String = r.get(3)?;
            let (budget, given): (i64, i64) = (r.get(5)?, r.get(6)?);
            let (released, returned): (i64, i64) = (r.get(7)?, r.get(8)?);
            // A voucher is made with its receipts, so it needs no report.
            let liquidated = if kind == "petty_cash" {
                released
            } else {
                r.get(9)?
            };
            let spent = (released - returned).max(liquidated);
            Ok(ProjectBudget {
                id: r.get(0)?,
                name: r.get(1)?,
                committee: r.get(2)?,
                kind,
                planned: r.get(4)?,
                budget,
                released,
                returned,
                liquidated,
                left: budget - spent,
                set_aside: given - released + returned,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}
