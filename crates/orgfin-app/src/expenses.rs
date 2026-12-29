// SPDX-License-Identifier: GPL-3.0-or-later
//! The expense workflow up to release: proposed, approved, DV issued, DV
//! signed, cash withdrawn (or N/A), released. Plus cancel and replace. What
//! comes after is in [`crate::liquidation`].
//!
//! Three kinds go through the same steps. A `standard` expense is released
//! before the money is spent. A `reimbursement` pays back receipts that are
//! already in. A `supplemental` one pays what the receipts of a released
//! expense came to above its release.

use std::collections::BTreeSet;

use orgfin_db::{ledger, postings, rules};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::cash::Share;
use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, total, Res,
};
use crate::documents::{InCharge, Issued};
use crate::liquidation::{self, Receipt, ReceiptInput};
use crate::papers;
use crate::resolutions::{activity_dates, authorizes, check_fund};
use crate::store::Store;
use crate::text::php;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineInput {
    pub particulars: String,
    /// Thousandths: 1.5 is 1500.
    pub quantity_milli: Option<i64>,
    pub unit_cost: Option<i64>,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseInput {
    /// Set when editing an expense whose DV is not issued yet.
    pub id: Option<i64>,
    /// `standard`, `reimbursement` or `supplemental`. It never changes.
    pub kind: String,
    /// The expense that a supplemental one adds to. Project, payee and
    /// amount then come from that expense, and `lines` is ignored.
    pub parent_id: Option<i64>,
    pub project_id: i64,
    /// Empty while the expense is only proposed.
    pub resolution_id: Option<i64>,
    pub payee_name: String,
    pub payee_position: Option<String>,
    /// Who proposed it with the payee, one name per line.
    #[serde(default)]
    pub other_proponents: Option<String>,
    pub purpose: String,
    pub activity_starts_on: Option<String>,
    pub activity_ends_on: Option<String>,
    pub lines: Vec<LineInput>,
    /// What the payee already paid for. Only a reimbursement has these here,
    /// and they become its lines.
    #[serde(default)]
    pub receipts: Vec<ReceiptInput>,
    /// Adds the contingency line. OrgFin computes its amount.
    pub contingency: bool,
    pub shares: Vec<Share>,
}

/// Creates or edits an expense. Its lines and shares lock once the DV is
/// issued.
pub fn save_expense(conn: &mut Connection, input: &ExpenseInput) -> Res<i64> {
    let mut input = input.clone();
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    match input.kind.as_str() {
        "standard" => {}
        "reimbursement" => {
            if input.contingency {
                return Err(rule("A reimbursement is for the exact amount paid."));
            }
            if input.receipts.is_empty() {
                return Err(rule("Add the receipts that were paid."));
            }
            input.lines = input
                .receipts
                .iter()
                .map(|r| LineInput {
                    particulars: r.particulars.clone(),
                    quantity_milli: r.quantity_milli,
                    unit_cost: r.unit_cost,
                    amount: r.amount,
                })
                .collect();
        }
        "supplemental" => supplement(&tx, &mut input)?,
        _ => return Err(rule("Choose what kind of expense this is.")),
    }
    if input.kind != "supplemental" && input.parent_id.is_some() {
        return Err(rule("Only an additional payment adds to another expense."));
    }
    let input = &input;
    let payee = required("The payee", &input.payee_name)?;
    let purpose = required("The purpose", &input.purpose)?;
    let (starts, ends) = (
        clean(&input.activity_starts_on),
        clean(&input.activity_ends_on),
    );
    activity_dates(&starts, &ends)?;
    if input.lines.is_empty() {
        return Err(rule("Add at least one budget line."));
    }
    for l in &input.lines {
        required("Every line's particulars", &l.particulars)?;
        if l.amount <= 0 {
            return Err(rule("Every line's amount must be more than zero."));
        }
        if l.quantity_milli.is_some_and(|q| q <= 0) || l.unit_cost.is_some_and(|u| u < 0) {
            return Err(rule(
                "A quantity must be more than zero, and a unit cost can't be negative.",
            ));
        }
    }
    let budget = total(input.lines.iter().map(|l| l.amount))?;

    let in_semester: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM project WHERE id = ?1 AND semester_id = ?2 AND kind = 'activity')",
        [input.project_id, sem.id],
        |r| r.get(0),
    )?;
    if !in_semester {
        return Err(rule("Choose a project of this semester."));
    }
    if let Some(res) = input.resolution_id {
        let other: Option<String> = tx
            .query_row(
                "SELECT p.name FROM expense x JOIN project p ON p.id = x.project_id
                  WHERE x.resolution_id = ?1 AND x.cancelled_on IS NULL AND x.id IS NOT ?2",
                params![res, input.id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(name) = other {
            return Err(rule(format!(
                "This resolution already releases the budget for {name}. One resolution has one DV."
            )));
        }
    }

    let id = match input.id {
        Some(id) => {
            let old = load(&tx, id)?;
            let (dv, cancelled) = (old.dv_document_id, old.cancelled_on.is_some());
            let (project, res) = (old.project_id, old.resolution_id);
            if old.kind != input.kind || old.parent_id != input.parent_id {
                return Err(rule(
                    "An expense can't become another kind. Cancel it and make a new one.",
                ));
            }
            if cancelled {
                return Err(rule("A cancelled expense can't be edited."));
            }
            if dv.is_some() {
                return Err(rule(
                    "The DV is issued, so this expense is locked. Cancel it and redo it instead.",
                ));
            }
            if project != input.project_id || (res.is_some() && res != input.resolution_id) {
                return Err(rule(
                    "An expense can't move to another project or resolution. Cancel it and make a new one.",
                ));
            }
            tx.execute(
                "UPDATE expense SET resolution_id = ?1, payee_name = ?2, payee_position = ?3, purpose = ?4,
                        activity_starts_on = ?5, activity_ends_on = ?6, other_proponents = ?8 WHERE id = ?7",
                params![
                    input.resolution_id,
                    payee,
                    clean(&input.payee_position),
                    purpose,
                    starts,
                    ends,
                    id,
                    names(&input.other_proponents)
                ],
            )?;
            tx.execute("DELETE FROM expense_line WHERE expense_id = ?1", [id])?;
            tx.execute("DELETE FROM expense_fund_share WHERE expense_id = ?1", [id])?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO expense (project_id, resolution_id, payee_name, payee_position, purpose,
                                      activity_starts_on, activity_ends_on, created_at, kind, parent_expense_id,
                                      other_proponents)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    input.project_id,
                    input.resolution_id,
                    payee,
                    clean(&input.payee_position),
                    purpose,
                    starts,
                    ends,
                    now(),
                    input.kind,
                    input.parent_id,
                    names(&input.other_proponents)
                ],
            )?;
            tx.last_insert_rowid()
        }
    };

    for (i, l) in input.lines.iter().enumerate() {
        tx.execute(
            "INSERT INTO expense_line (expense_id, line_no, particulars, quantity_milli, unit_cost, amount)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                i as i64 + 1,
                l.particulars.trim(),
                l.quantity_milli,
                l.unit_cost,
                l.amount
            ],
        )?;
    }
    if input.contingency {
        let bp: i64 = tx.query_row("SELECT contingency_bp FROM org", [], |r| r.get(0))?;
        let amount = rules::contingency(budget, bp);
        total([budget, amount])?;
        if amount > 0 {
            let percent = crate::text::quantity(bp * 10);
            tx.execute(
                "INSERT INTO expense_line (expense_id, line_no, particulars, amount, is_contingency)
                 VALUES (?1, ?2, ?3, ?4, 1)",
                params![
                    id,
                    input.lines.len() as i64 + 1,
                    format!("Contingency ({percent}%)"),
                    amount
                ],
            )?;
        }
    }
    if input.kind == "reimbursement" {
        save_paid_receipts(&tx, id, &input.receipts)?;
    }
    let mut seen = BTreeSet::new();
    for s in &input.shares {
        check_fund(&tx, sem.id, s.fund_id)?;
        if s.amount <= 0 {
            return Err(rule("Every fund's share must be more than zero."));
        }
        if !seen.insert(s.fund_id) {
            return Err(rule("A fund appears twice. Combine its shares."));
        }
        tx.execute(
            "INSERT INTO expense_fund_share (expense_id, fund_id, amount) VALUES (?1, ?2, ?3)",
            params![id, s.fund_id, s.amount],
        )?;
    }
    let after = serde_json::to_value(input)?;
    audit(&tx, "save_expense", "expense", Some(id), None, Some(after))?;
    tx.commit()?;
    Ok(id)
}

/// Names, one per line, without blank lines.
fn names(text: &Option<String>) -> Option<String> {
    let names: Vec<&str> = text
        .iter()
        .flat_map(|t| t.lines())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    (!names.is_empty()).then(|| names.join("\n"))
}

/// Fills an additional payment from the expense it adds to. Its amount is
/// what the receipts are above everything released so far.
fn supplement(conn: &Connection, input: &mut ExpenseInput) -> Res<()> {
    let parent = load(
        conn,
        input
            .parent_id
            .ok_or_else(|| rule("Choose the expense that was overspent."))?,
    )?;
    let over = overspent(conn, &parent)?;
    let open: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM expense WHERE parent_expense_id = ?1 AND released_on IS NULL
                           AND cancelled_on IS NULL AND id IS NOT ?2)",
        params![parent.id, input.id],
        |r| r.get(0),
    )?;
    if open {
        return Err(rule(
            "An additional payment for this expense is already being prepared.",
        ));
    }
    let dv = parent.dv_number.unwrap_or_default();
    input.project_id = parent.project_id;
    input.payee_name = parent.payee_name;
    input.payee_position = parent.payee_position;
    input.other_proponents = parent.other_proponents;
    input.activity_starts_on = parent.activity_starts_on;
    input.activity_ends_on = parent.activity_ends_on;
    input.contingency = false;
    input.lines = vec![LineInput {
        particulars: format!("Spent above the release under DV No. {dv}, by the receipts"),
        quantity_milli: None,
        unit_cost: None,
        amount: over,
    }];
    Ok(())
}

/// How much the receipts of a released expense are above what was released.
fn overspent(conn: &Connection, parent: &Expense) -> Res<i64> {
    if parent.kind != "standard" || parent.stage != "released" {
        return Err(rule(
            "An additional payment is for a released expense whose receipts are still open.",
        ));
    }
    let over = liquidation::spent(conn, parent.id)? - liquidation::released(conn, parent.id)?;
    if over <= 0 {
        return Err(rule("The receipts are not more than what was released."));
    }
    Ok(over)
}

/// Writes the receipts of a reimbursement as they are on the form.
fn save_paid_receipts(conn: &Connection, expense_id: i64, receipts: &[ReceiptInput]) -> Res<()> {
    let kept: BTreeSet<i64> = receipts.iter().filter_map(|r| r.id).collect();
    let old: Vec<i64> = conn
        .prepare("SELECT id FROM expense_receipt WHERE expense_id = ?1")?
        .query_map([expense_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in old.into_iter().filter(|id| !kept.contains(id)) {
        liquidation::delete_receipt_row(conn, expense_id, id)?;
    }
    liquidation::ungroup(conn, expense_id)?;
    for r in receipts {
        liquidation::write_receipt(conn, expense_id, r)?;
    }
    liquidation::group_by_number(conn, expense_id)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseRow {
    pub id: i64,
    pub kind: String,
    pub stage: String,
    pub project: String,
    pub payee: String,
    pub resolution: Option<String>,
    pub dv_number: Option<String>,
    /// Of the DV, or the day the expense was added when it has none.
    pub date: String,
    pub total: i64,
    pub activity_ends_on: Option<String>,
    pub released_on: Option<String>,
}

pub fn list_expenses(conn: &Connection) -> Res<Vec<ExpenseRow>> {
    let sem = open_semester(conn)?;
    let rows = conn
        .prepare(
            "SELECT x.id, s.stage, p.name, x.payee_name, r.number, d.number,
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_line WHERE expense_id = x.id),
                    x.activity_ends_on, x.released_on, COALESCE(d.issued_on, substr(x.created_at, 1, 10)),
                    x.kind
               FROM expense x
               JOIN expense_status s ON s.expense_id = x.id
               JOIN project p ON p.id = x.project_id
               LEFT JOIN resolution r ON r.id = x.resolution_id
               LEFT JOIN document d ON d.id = x.dv_document_id
              WHERE s.semester_id = ?1 ORDER BY x.id DESC",
        )?
        .query_map([sem.id], |r| {
            Ok(ExpenseRow {
                id: r.get(0)?,
                stage: r.get(1)?,
                project: r.get(2)?,
                payee: r.get(3)?,
                resolution: r.get(4)?,
                dv_number: r.get(5)?,
                total: r.get(6)?,
                activity_ends_on: r.get(7)?,
                released_on: r.get(8)?,
                date: r.get(9)?,
                kind: r.get(10)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseLine {
    pub particulars: String,
    pub quantity_milli: Option<i64>,
    pub unit_cost: Option<i64>,
    pub amount: i64,
    pub is_contingency: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundShare {
    pub fund_id: i64,
    pub fund: String,
    pub amount: i64,
    /// The fund's cash now.
    pub balance: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readiness {
    /// The DV can't be issued until these are fixed.
    pub blocks: Vec<String>,
    /// Worth a look, but the treasurer may go on.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Expense {
    pub id: i64,
    pub kind: String,
    /// The expense that an additional payment adds to, and its DV.
    pub parent_id: Option<i64>,
    pub parent_dv: Option<String>,
    pub stage: String,
    pub project_id: i64,
    pub project: String,
    pub proposal_no: Option<String>,
    pub resolution_id: Option<i64>,
    pub resolution: Option<String>,
    pub resolution_title: Option<String>,
    pub payee_name: String,
    pub payee_position: Option<String>,
    pub other_proponents: Option<String>,
    pub purpose: String,
    pub activity_starts_on: Option<String>,
    pub activity_ends_on: Option<String>,
    pub dv_document_id: Option<i64>,
    pub dv_number: Option<String>,
    pub dv_issued_on: Option<String>,
    pub dv_signed_on: Option<String>,
    pub withdrawn_on: Option<String>,
    pub withdrawal_slip_no: Option<String>,
    pub released_on: Option<String>,
    pub rer_document_id: Option<i64>,
    pub rer_number: Option<String>,
    pub cancelled_on: Option<String>,
    pub cancel_reason: Option<String>,
    pub replaces: Option<i64>,
    pub replaced_by: Option<i64>,
    pub total: i64,
    pub lines: Vec<ExpenseLine>,
    /// What a reimbursement pays back.
    pub receipts: Vec<Receipt>,
    pub shares: Vec<FundShare>,
    pub readiness: Readiness,
}

pub fn get_expense(conn: &mut Connection, id: i64) -> Res<Expense> {
    let tx = conn.transaction()?;
    let mut x = load(&tx, id)?;
    if x.dv_document_id.is_none() && x.cancelled_on.is_none() {
        x.readiness = readiness(&tx, &x)?;
    }
    Ok(x)
}

pub(crate) fn load(conn: &Connection, id: i64) -> Res<Expense> {
    let mut x = conn
        .query_row(
            "SELECT x.id, s.stage, x.project_id, p.name, p.proposal_no, x.resolution_id, r.number, r.title,
                    x.payee_name, x.payee_position, x.purpose, x.activity_starts_on, x.activity_ends_on,
                    x.dv_document_id, d.number, d.issued_on, x.dv_signed_on, x.withdrawn_on,
                    x.withdrawal_slip_no, x.released_on, x.cancelled_on, d.void_reason, x.replaces_expense_id,
                    (SELECT id FROM expense n WHERE n.replaces_expense_id = x.id),
                    x.kind, x.parent_expense_id, md.number, x.rer_document_id, rd.number,
                    x.other_proponents
               FROM expense x
               JOIN expense_status s ON s.expense_id = x.id
               JOIN project p ON p.id = x.project_id
               LEFT JOIN resolution r ON r.id = x.resolution_id
               LEFT JOIN document d ON d.id = x.dv_document_id
               LEFT JOIN document rd ON rd.id = x.rer_document_id
               LEFT JOIN expense m ON m.id = x.parent_expense_id
               LEFT JOIN document md ON md.id = m.dv_document_id
              WHERE x.id = ?1",
            [id],
            |r| {
                Ok(Expense {
                    id: r.get(0)?,
                    stage: r.get(1)?,
                    project_id: r.get(2)?,
                    project: r.get(3)?,
                    proposal_no: r.get(4)?,
                    resolution_id: r.get(5)?,
                    resolution: r.get(6)?,
                    resolution_title: r.get(7)?,
                    payee_name: r.get(8)?,
                    payee_position: r.get(9)?,
                    purpose: r.get(10)?,
                    activity_starts_on: r.get(11)?,
                    activity_ends_on: r.get(12)?,
                    dv_document_id: r.get(13)?,
                    dv_number: r.get(14)?,
                    dv_issued_on: r.get(15)?,
                    dv_signed_on: r.get(16)?,
                    withdrawn_on: r.get(17)?,
                    withdrawal_slip_no: r.get(18)?,
                    released_on: r.get(19)?,
                    cancelled_on: r.get(20)?,
                    cancel_reason: r.get(21)?,
                    replaces: r.get(22)?,
                    replaced_by: r.get(23)?,
                    kind: r.get(24)?,
                    parent_id: r.get(25)?,
                    parent_dv: r.get(26)?,
                    rer_document_id: r.get(27)?,
                    rer_number: r.get(28)?,
                    other_proponents: r.get(29)?,
                    total: 0,
                    lines: Vec::new(),
                    receipts: Vec::new(),
                    shares: Vec::new(),
                    readiness: Readiness::default(),
                })
            },
        )
        .optional()?
        .ok_or_else(|| rule("That expense does not exist."))?;
    x.lines = conn
        .prepare(
            "SELECT particulars, quantity_milli, unit_cost, amount, is_contingency
               FROM expense_line WHERE expense_id = ?1 ORDER BY line_no",
        )?
        .query_map([id], |r| {
            Ok(ExpenseLine {
                particulars: r.get(0)?,
                quantity_milli: r.get(1)?,
                unit_cost: r.get(2)?,
                amount: r.get(3)?,
                is_contingency: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    x.total = total(x.lines.iter().map(|l| l.amount))?;
    x.shares = conn
        .prepare(
            "SELECT s.fund_id, b.name, s.amount, b.balance FROM expense_fund_share s
               JOIN fund_balance b ON b.fund_id = s.fund_id JOIN fund f ON f.id = s.fund_id
              WHERE s.expense_id = ?1 ORDER BY f.sort_order, f.id",
        )?
        .query_map([id], |r| {
            Ok(FundShare {
                fund_id: r.get(0)?,
                fund: r.get(1)?,
                amount: r.get(2)?,
                balance: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    if x.kind == "reimbursement" {
        x.receipts = liquidation::receipts(conn, &x)?;
    }
    Ok(x)
}

/// Everything that stands between this expense and its DV.
pub(crate) fn readiness(tx: &rusqlite::Transaction, x: &Expense) -> Res<Readiness> {
    let mut out = Readiness::default();
    if x.resolution_id.is_none() {
        out.blocks
            .push("No resolution has released this budget yet.".to_owned());
    }
    let shares = total(x.shares.iter().map(|s| s.amount))?;
    if x.total <= 0 {
        out.blocks.push("The DV total is zero.".to_owned());
    }
    if x.kind == "reimbursement" {
        let paid = total(x.receipts.iter().map(|r| r.amount))?;
        if paid != x.total {
            out.blocks.push(format!(
                "The receipts add up to {}, but the DV total is {}.",
                php(paid),
                php(x.total)
            ));
        }
    }
    if let Some(parent) = x.parent_id {
        match overspent(tx, &load(tx, parent)?) {
            Ok(over) if over == x.total => {}
            Ok(over) => out.blocks.push(format!(
                "The receipts are now {} above the release, not {}. Edit this payment to bring it up to date.",
                php(over),
                php(x.total)
            )),
            Err(e) => out.blocks.push(e.message),
        }
    }
    if shares != x.total {
        out.blocks.push(format!(
            "The fund shares add up to {}, but the DV total is {}.",
            php(shares),
            php(x.total)
        ));
    }
    for role in ["treasurer", "president", "adviser"] {
        let named: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM officer o JOIN semester s ON s.academic_year_id = o.academic_year_id
                             WHERE s.status = 'open' AND o.role_key = ?1)",
            [role],
            |r| r.get(0),
        )?;
        if !named {
            out.blocks.push(format!(
                "The {role} signs the DV, but no name is set in Settings."
            ));
        }
    }
    for s in &x.shares {
        // The strict cash check.
        if s.balance < s.amount {
            out.blocks.push(format!(
                "{} holds {}, short by {}.",
                s.fund,
                php(s.balance),
                php(s.amount - s.balance)
            ));
            continue;
        }
        let committed: i64 = tx.query_row(
            "SELECT COALESCE(SUM(o.amount), 0) FROM expense_fund_share o JOIN expense y ON y.id = o.expense_id
              WHERE o.fund_id = ?1 AND y.id <> ?2 AND y.dv_document_id IS NOT NULL
                AND y.released_on IS NULL AND y.cancelled_on IS NULL",
            [s.fund_id, x.id],
            |r| r.get(0),
        )?;
        if committed > 0 && s.balance - committed < s.amount {
            out.warnings.push(format!(
                "Other issued DVs still have {} to release from {}. It can't cover them all.",
                php(committed),
                s.fund
            ));
        }
    }
    for s in &x.shares {
        let restricted: bool = tx.query_row(
            "SELECT restricted FROM fund WHERE id = ?1",
            [s.fund_id],
            |r| r.get(0),
        )?;
        if restricted {
            let ok = match x.resolution_id {
                Some(res) => authorizes(tx, res, s.fund_id)?,
                None => false,
            };
            if !ok {
                out.blocks.push(format!(
                    "{} is restricted, and the resolution is not marked as authorizing its use.",
                    s.fund
                ));
            }
        }
    }
    for (fund, over) in ledger::allocation_shortfalls(tx, x.id)? {
        let name = x
            .shares
            .iter()
            .find(|s| s.fund_id == fund)
            .map_or("A fund", |s| s.fund.as_str());
        out.warnings.push(format!(
            "The share of {name} is {} more than what is still allocated to {}.",
            php(over),
            x.project
        ));
    }
    for l in &x.lines {
        if let (Some(q), Some(u)) = (l.quantity_milli, l.unit_cost) {
            let expected = (i128::from(q) * i128::from(u) + 500) / 1000;
            if expected != i128::from(l.amount) {
                out.warnings.push(format!(
                    "{}: {} at {} is {}, not {}.",
                    l.particulars,
                    crate::text::quantity(q),
                    php(u),
                    php(i64::try_from(expected).unwrap_or(i64::MAX)),
                    php(l.amount)
                ));
            }
        }
    }
    Ok(out)
}

/// Records that everyone signed the DV.
pub fn mark_signed(conn: &mut Connection, id: i64, date: &str) -> Res<()> {
    let tx = conn.transaction()?;
    let x = load(&tx, id)?;
    if x.stage != "dv_issued" {
        return Err(rule("Only an issued, unsigned DV can be marked signed."));
    }
    let issued = x.dv_issued_on.as_deref().unwrap_or_default();
    check_order("The DV's issue", issued, "The signing date", date)?;
    tx.execute(
        "UPDATE expense SET dv_signed_on = ?1 WHERE id = ?2",
        params![date, id],
    )?;
    audit(
        &tx,
        "mark_signed",
        "expense",
        Some(id),
        None,
        Some(json!({ "date": date })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Withdraws the DV total from a bank account into Cash on Hand.
pub fn withdraw(
    conn: &mut Connection,
    id: i64,
    bank_id: i64,
    date: &str,
    slip_no: &str,
) -> Res<i64> {
    let slip = required("The withdrawal slip number", slip_no)?;
    let tx = conn.transaction()?;
    let x = load(&tx, id)?;
    let signed = x
        .dv_signed_on
        .as_deref()
        .ok_or_else(|| rule("The DV must be signed before withdrawing cash."))?;
    check_order("The DV's signing", signed, "The withdrawal date", date)?;
    let entry = postings::withdraw_for_expense(&tx, id, bank_id, date, Some(&slip), &now())?;
    audit(
        &tx,
        "withdraw",
        "expense",
        Some(id),
        None,
        Some(json!({ "date": date, "bankId": bank_id, "slip": slip, "entry": entry })),
    )?;
    tx.commit()?;
    Ok(entry)
}

/// Hands the cash to the payee: the funds are charged here. Someone who is
/// paid back also signs a numbered Reimbursement Expense Receipt, which is
/// returned.
pub fn release(
    conn: &mut Connection,
    store: &Store,
    id: i64,
    date: &str,
    in_charge: &InCharge,
) -> Res<Option<Issued>> {
    let tx = conn.transaction()?;
    let x = load(&tx, id)?;
    let (what, earliest) = match (&x.withdrawn_on, &x.dv_signed_on) {
        (Some(d), _) => ("The withdrawal", d),
        (None, Some(d)) => ("The DV's signing", d),
        _ => return Err(rule("The DV must be signed before release.")),
    };
    check_order(what, earliest, "The release date", date)?;
    let entry = postings::release_expense(&tx, id, date, &now())?;
    let rer = if x.kind == "standard" {
        None
    } else {
        Some(papers::issue_rer(&tx, store, &x, date, in_charge)?)
    };
    audit(
        &tx,
        "release",
        "expense",
        Some(id),
        None,
        Some(json!({ "date": date, "entry": entry, "receipt": rer.as_ref().map(|r| &r.number) })),
    )?;
    tx.commit()?;
    Ok(rer)
}

/// Cancels an expense at any stage before liquidation. A release is reversed
/// and the DV voided; its number stays used. With `redo`, a fresh copy is made
/// under the same resolution, ready to correct, and its id is returned.
pub fn cancel(
    conn: &mut Connection,
    id: i64,
    date: &str,
    reason: &str,
    by: &str,
    redo: bool,
) -> Res<Option<i64>> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let x = load(&tx, id)?;
    // The receipts of a reimbursement are in from the start.
    let liquidating = if x.kind == "reimbursement" {
        ["liquidated", "closed"].contains(&x.stage.as_str())
    } else {
        ["receipts_in", "liquidated", "closed"].contains(&x.stage.as_str())
    };
    if liquidating {
        return Err(rule(
            "This expense is being liquidated. Open its receipts again first, on the Liquidation Reports page.",
        ));
    }
    let last = [
        &x.released_on,
        &x.withdrawn_on,
        &x.dv_signed_on,
        &x.dv_issued_on,
    ]
    .into_iter()
    .flatten()
    .next();
    match last {
        Some(last) => check_order("The last step", last, "The date", date)?,
        None => {
            parse_date("The date", date)?;
        }
    }
    let at = now();
    let reversals = postings::cancel_expense(&tx, id, date, &reason, &by, &at)?;
    let new = if redo {
        Some(postings::replace_expense(&tx, id, &at)?)
    } else {
        None
    };
    audit(
        &tx,
        "cancel",
        "expense",
        Some(id),
        None,
        Some(
            json!({ "date": date, "reason": reason, "recordedBy": by, "reversals": reversals, "replacement": new }),
        ),
    )?;
    tx.commit()?;
    Ok(new)
}
