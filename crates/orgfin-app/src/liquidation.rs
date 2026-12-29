// SPDX-License-Identifier: GPL-3.0-or-later
//! After the release: the receipts, the cash that comes back, the liquidation
//! report, its adoption and the end of the expense.

use orgfin_db::{postings, rules};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, total, Res,
};
use crate::documents::{issue, letterhead, signatory, InCharge, Issued};
use crate::expenses::{self, Expense};
use crate::papers;
use crate::store::Store;
use crate::text::{in_words, long_date, php, quantity, short_date};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptInput {
    /// Set when correcting a receipt already entered.
    pub id: Option<i64>,
    pub expense_id: i64,
    pub date: String,
    /// Official receipt or invoice number. Empty when there is none.
    pub reference: Option<String>,
    pub particulars: String,
    /// Thousandths: 1.5 is 1500.
    pub quantity_milli: Option<i64>,
    pub unit_cost: Option<i64>,
    pub amount: i64,
}

/// One receipt with everything on it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperInput {
    /// Any item of the receipt being corrected. Empty for a new one.
    pub id: Option<i64>,
    pub expense_id: i64,
    pub date: String,
    /// Official receipt or invoice number. Empty when there is none.
    pub reference: Option<String>,
    /// Paid with someone's own money, and paid back from the released cash.
    pub own_money: bool,
    pub items: Vec<ItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemInput {
    /// Set for an item already entered.
    pub id: Option<i64>,
    /// The budget line it was spent on. Empty when it was not in the budget.
    pub line_id: Option<i64>,
    pub particulars: String,
    pub quantity_milli: Option<i64>,
    pub unit_cost: Option<i64>,
    pub amount: i64,
}

/// One item of a receipt.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: i64,
    /// The first item of the same receipt, this one included.
    pub paper: i64,
    pub line_id: Option<i64>,
    pub own_money: bool,
    pub date: String,
    pub reference: Option<String>,
    pub particulars: String,
    pub quantity_milli: Option<i64>,
    pub unit_cost: Option<i64>,
    pub amount: i64,
    /// Who signed the Acknowledgement Receipt, when there is no official one.
    pub vendor: Option<String>,
    pub ar_document_id: Option<i64>,
    pub ar_number: Option<String>,
    /// What looks wrong. The treasurer may go on.
    pub flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Liquidation {
    pub expense_id: i64,
    /// `standard` or `reimbursement`.
    pub kind: String,
    /// `released`, `receipts_in`, `liquidated` or `closed`.
    pub stage: String,
    pub project: String,
    pub payee: String,
    pub dv_number: String,
    pub released_on: String,
    /// Additional payments included.
    pub released: i64,
    pub spent: i64,
    pub receipts_due: String,
    pub report_due: String,
    /// The next thing expected is past its date.
    pub overdue: bool,
    pub receipts_complete_on: Option<String>,
    pub crr_document_id: Option<i64>,
    pub crr_number: Option<String>,
    pub lr_document_id: Option<i64>,
    pub lr_number: Option<String>,
    pub lr_issued_on: Option<String>,
    pub adopted_on: Option<String>,
    pub closed_on: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetUse {
    pub line_id: i64,
    pub particulars: String,
    pub budget: i64,
    pub spent: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundUse {
    pub fund: String,
    pub released: i64,
    pub returned: i64,
}

/// A payment for what was spent above the release.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Additional {
    pub expense_id: i64,
    pub stage: String,
    pub dv_number: Option<String>,
    pub released_on: Option<String>,
    pub amount: i64,
    pub rer_document_id: Option<i64>,
    pub rer_number: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiquidationDetail {
    #[serde(flatten)]
    pub row: Liquidation,
    pub activity_starts_on: Option<String>,
    pub activity_ends_on: Option<String>,
    pub receipts: Vec<Receipt>,
    /// The lines of the DV, with what the receipts say was spent on each.
    pub budget: Vec<BudgetUse>,
    /// How the excess goes back to each fund.
    pub funds: Vec<FundUse>,
    pub rer_document_id: Option<i64>,
    pub rer_number: Option<String>,
    pub additional: Vec<Additional>,
}

fn add_days(iso: &str, days: i64) -> String {
    chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.checked_add_signed(chrono::Duration::days(days)))
        .map_or_else(|| iso.to_owned(), |d| d.format("%Y-%m-%d").to_string())
}

/// Every released expense of the open semester. Those still to finish come
/// first, the earliest due date on top. `today` is the treasurer's local date.
pub fn list(conn: &Connection, today: &str) -> Res<Vec<Liquidation>> {
    let sem = open_semester(conn)?;
    let mut rows = query(conn, "s.semester_id = ?1", sem.id, today)?;
    rows.sort_by_key(|r| {
        let due = match r.stage.as_str() {
            "released" => &r.receipts_due,
            _ => &r.report_due,
        };
        (r.stage == "closed", !r.overdue, due.clone(), r.expense_id)
    });
    Ok(rows)
}

fn query(conn: &Connection, filter: &str, id: i64, today: &str) -> Res<Vec<Liquidation>> {
    let (receipt_days, report_days): (i64, i64) = conn.query_row(
        "SELECT receipt_due_days, liquidation_due_days FROM org",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let rows = conn
        .prepare(&format!(
            "SELECT x.id, s.stage, p.name, x.payee_name, d.number, x.released_on,
                    (SELECT COALESCE(SUM(n.amount), 0) FROM expense_line n JOIN expense o ON o.id = n.expense_id
                      WHERE o.id = x.id OR (o.parent_expense_id = x.id AND o.released_on IS NOT NULL
                                            AND o.cancelled_on IS NULL)),
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_id = x.id),
                    max(COALESCE(x.activity_ends_on, x.released_on), x.released_on),
                    x.receipts_complete_on, x.crr_document_id, c.number, x.lr_document_id, l.number,
                    l.issued_on, x.lr_adopted_on, x.closed_on, x.kind
               FROM expense x
               JOIN expense_status s ON s.expense_id = x.id
               JOIN project p ON p.id = x.project_id
               JOIN document d ON d.id = x.dv_document_id
               LEFT JOIN document c ON c.id = x.crr_document_id
               LEFT JOIN document l ON l.id = x.lr_document_id
              WHERE x.kind <> 'supplemental'
                AND s.stage IN ('released', 'receipts_in', 'liquidated', 'closed') AND {filter}"
        ))?
        .query_map([id], |r| {
            let stage: String = r.get(1)?;
            // The activity's end, or the release when that came later.
            let from: String = r.get(8)?;
            let receipts_due = add_days(&from, receipt_days);
            let report_due = add_days(&from, report_days);
            Ok(Liquidation {
                expense_id: r.get(0)?,
                project: r.get(2)?,
                payee: r.get(3)?,
                dv_number: r.get(4)?,
                released_on: r.get(5)?,
                released: r.get(6)?,
                spent: r.get(7)?,
                overdue: match stage.as_str() {
                    "released" => today > receipts_due.as_str(),
                    "receipts_in" => today > report_due.as_str(),
                    _ => false,
                },
                stage,
                receipts_due,
                report_due,
                receipts_complete_on: r.get(9)?,
                crr_document_id: r.get(10)?,
                crr_number: r.get(11)?,
                lr_document_id: r.get(12)?,
                lr_number: r.get(13)?,
                lr_issued_on: r.get(14)?,
                adopted_on: r.get(15)?,
                closed_on: r.get(16)?,
                kind: r.get(17)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn load(conn: &Connection, expense_id: i64, today: &str) -> Res<Liquidation> {
    query(conn, "x.id = ?1", expense_id, today)?
        .pop()
        .ok_or_else(|| rule("The cash for this expense has not been released."))
}

pub fn get(conn: &Connection, expense_id: i64, today: &str) -> Res<LiquidationDetail> {
    let row = load(conn, expense_id, today)?;
    let x = expenses::load(conn, expense_id)?;
    Ok(LiquidationDetail {
        receipts: receipts(conn, &x)?,
        budget: budget_use(conn, expense_id)?,
        funds: fund_use(conn, &x, row.released - row.spent)?,
        additional: additional(conn, expense_id)?,
        rer_document_id: x.rer_document_id,
        rer_number: x.rer_number,
        activity_starts_on: x.activity_starts_on,
        activity_ends_on: x.activity_ends_on,
        row,
    })
}

fn budget_use(conn: &Connection, expense_id: i64) -> Res<Vec<BudgetUse>> {
    let rows = conn
        .prepare(
            "SELECT l.id, l.particulars, l.amount,
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_line_id = l.id)
               FROM expense_line l WHERE l.expense_id = ?1 ORDER BY l.line_no",
        )?
        .query_map([expense_id], |r| {
            Ok(BudgetUse {
                line_id: r.get(0)?,
                particulars: r.get(1)?,
                budget: r.get(2)?,
                spent: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// The payments that add to an expense, cancelled ones left out.
fn additional(conn: &Connection, expense_id: i64) -> Res<Vec<Additional>> {
    let rows = conn
        .prepare(
            "SELECT x.id, s.stage, d.number, x.released_on,
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_line WHERE expense_id = x.id),
                    x.rer_document_id, r.number
               FROM expense x JOIN expense_status s ON s.expense_id = x.id
               LEFT JOIN document d ON d.id = x.dv_document_id
               LEFT JOIN document r ON r.id = x.rer_document_id
              WHERE x.parent_expense_id = ?1 AND x.cancelled_on IS NULL ORDER BY x.id",
        )?
        .query_map([expense_id], |r| {
            Ok(Additional {
                expense_id: r.get(0)?,
                stage: r.get(1)?,
                dv_number: r.get(2)?,
                released_on: r.get(3)?,
                amount: r.get(4)?,
                rer_document_id: r.get(5)?,
                rer_number: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// What the receipts of an expense add up to.
pub(crate) fn spent(conn: &Connection, expense_id: i64) -> Res<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_id = ?1",
        [expense_id],
        |r| r.get(0),
    )?)
}

/// What went out for an expense so far, additional payments included.
pub(crate) fn released(conn: &Connection, expense_id: i64) -> Res<i64> {
    Ok(load(conn, expense_id, "")?.released)
}

/// The same split the cash return posts: in proportion to each fund's share.
/// Additional payments add to what a fund released, and return nothing.
fn fund_use(conn: &Connection, x: &Expense, back: i64) -> Res<Vec<FundUse>> {
    let weights: Vec<i64> = x.shares.iter().map(|s| s.amount).collect();
    let split = rules::pro_rata(back.max(0), &weights)
        .ok_or_else(|| rule("This expense has no fund shares."))?;
    let mut out: Vec<FundUse> = x
        .shares
        .iter()
        .zip(split)
        .map(|(s, returned)| FundUse {
            fund: s.fund.clone(),
            released: s.amount,
            returned,
        })
        .collect();
    let added: Vec<(String, i64)> = conn
        .prepare(
            "SELECT f.name, SUM(s.amount) FROM expense_fund_share s JOIN expense o ON o.id = s.expense_id
               JOIN fund f ON f.id = s.fund_id
              WHERE o.parent_expense_id = ?1 AND o.released_on IS NOT NULL AND o.cancelled_on IS NULL
              GROUP BY f.id ORDER BY f.sort_order, f.id",
        )?
        .query_map([x.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (fund, amount) in added {
        match out.iter_mut().find(|f| f.fund == fund) {
            Some(f) => f.released += amount,
            None => out.push(FundUse {
                fund,
                released: amount,
                returned: 0,
            }),
        }
    }
    Ok(out)
}

pub(crate) fn receipts(conn: &Connection, x: &Expense) -> Res<Vec<Receipt>> {
    let mut rows: Vec<Receipt> = conn
        .prepare(
            "SELECT r.id, r.receipt_date, r.reference, r.particulars, r.quantity_milli, r.unit_cost, r.amount,
                    r.vendor_name, r.ar_document_id, d.number,
                    COALESCE((SELECT min(o.id) FROM expense_receipt o
                               WHERE o.expense_id = r.expense_id AND o.slip = r.slip), r.id) AS paper,
                    r.expense_line_id, r.own_money
               FROM expense_receipt r LEFT JOIN document d ON d.id = r.ar_document_id
              WHERE r.expense_id = ?1 ORDER BY r.receipt_date, paper, r.id",
        )?
        .query_map([x.id], |r| {
            Ok(Receipt {
                id: r.get(0)?,
                date: r.get(1)?,
                reference: r.get(2)?,
                particulars: r.get(3)?,
                quantity_milli: r.get(4)?,
                unit_cost: r.get(5)?,
                amount: r.get(6)?,
                vendor: r.get(7)?,
                ar_document_id: r.get(8)?,
                ar_number: r.get(9)?,
                paper: r.get(10)?,
                line_id: r.get(11)?,
                own_money: r.get(12)?,
                flags: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let numbers: Vec<(i64, String)> = rows
        .iter()
        .filter_map(|r| Some((r.paper, r.reference.as_ref()?.trim().to_lowercase())))
        .collect();
    for r in &mut rows {
        let twice = r.id == r.paper
            && r.reference.as_ref().is_some_and(|n| {
                let n = n.trim().to_lowercase();
                numbers.iter().any(|(p, o)| *p != r.paper && *o == n)
            });
        if twice {
            r.flags
                .push("Another receipt here has the same number.".to_owned());
        }
        if let (Some(q), Some(u)) = (r.quantity_milli, r.unit_cost) {
            let expected = (i128::from(q) * i128::from(u) + 500) / 1000;
            if expected != i128::from(r.amount) {
                r.flags.push(format!(
                    "{} at {} is {}, not {}.",
                    quantity(q),
                    php(u),
                    php(i64::try_from(expected).unwrap_or(i64::MAX)),
                    php(r.amount)
                ));
            }
        }
        // Said once for each receipt, not for each of its items.
        if r.id != r.paper {
            continue;
        }
        // With only one of the two dates set, the activity is that one day.
        let starts = x
            .activity_starts_on
            .as_ref()
            .or(x.activity_ends_on.as_ref());
        let ends = x
            .activity_ends_on
            .as_ref()
            .or(x.activity_starts_on.as_ref());
        if starts.is_some_and(|s| r.date < *s) {
            r.flags.push("Dated before the activity.".to_owned());
        } else if ends.is_some_and(|e| r.date > *e) {
            r.flags.push("Dated after the activity.".to_owned());
        }
    }
    Ok(rows)
}

fn check_stage(conn: &Connection, expense_id: i64, wanted: &str, message: &str) -> Res<Expense> {
    let x = expenses::load(conn, expense_id)?;
    if x.stage != wanted {
        return Err(rule(message));
    }
    Ok(x)
}

const LOCKED: &str =
    "Receipts can be changed only after the release and before they are marked complete.";

/// The items on the same paper as item `?1`.
pub(crate) const SAME_PAPER: &str =
    "SELECT o.id FROM expense_receipt o JOIN expense_receipt i ON i.id = ?1
      WHERE o.id = i.id OR (o.expense_id = i.expense_id AND o.slip = i.slip)";

fn same_paper(conn: &Connection, expense_id: i64, id: i64) -> Res<Vec<i64>> {
    snapshot(conn, expense_id, id)?;
    let ids = conn
        .prepare(&format!("{SAME_PAPER} ORDER BY o.id"))?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

/// Adds or corrects a receipt with its items. Returns its first item.
pub fn save_receipt(conn: &mut Connection, input: &PaperInput) -> Res<i64> {
    let tx = conn.transaction()?;
    let expense_id = input.expense_id;
    check_stage(&tx, expense_id, "released", LOCKED)?;
    if input.items.is_empty() {
        return Err(rule("Add at least one item."));
    }
    let old = match input.id {
        Some(id) => same_paper(&tx, expense_id, id)?,
        None => Vec::new(),
    };
    if input
        .items
        .iter()
        .filter_map(|i| i.id)
        .any(|id| !old.contains(&id))
    {
        return Err(rule("That item is not on this receipt."));
    }
    for id in old
        .iter()
        .filter(|id| !input.items.iter().any(|i| i.id == Some(**id)))
    {
        delete_receipt_row(&tx, expense_id, *id)?;
    }
    if input.items.iter().any(|i| i.id.is_none()) {
        for id in &old {
            no_paper(&tx, *id)?;
        }
    }
    let slip: i64 = tx.query_row(
        "SELECT COALESCE((SELECT slip FROM expense_receipt WHERE id = ?2),
                         (SELECT COALESCE(max(slip), 0) + 1 FROM expense_receipt WHERE expense_id = ?1))",
        params![expense_id, old.first()],
        |r| r.get(0),
    )?;
    // The items come off the receipt first, because its date and number can
    // change only while no other item still has the old ones.
    tx.execute(
        "UPDATE expense_receipt SET slip = NULL WHERE expense_id = ?1 AND slip = ?2",
        [expense_id, slip],
    )?;
    let mut first = i64::MAX;
    for i in &input.items {
        let known = match i.line_id {
            Some(line) => tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM expense_line WHERE id = ?1 AND expense_id = ?2)",
                [line, expense_id],
                |r| r.get(0),
            )?,
            None => true,
        };
        if !known {
            return Err(rule("Choose a budget line of this expense."));
        }
        let id = write_receipt(
            &tx,
            expense_id,
            &ReceiptInput {
                id: i.id,
                expense_id,
                date: input.date.clone(),
                reference: input.reference.clone(),
                particulars: i.particulars.clone(),
                quantity_milli: i.quantity_milli,
                unit_cost: i.unit_cost,
                amount: i.amount,
            },
        )?;
        tx.execute(
            "UPDATE expense_receipt SET slip = ?1, expense_line_id = ?2, own_money = ?3 WHERE id = ?4",
            params![slip, i.line_id, input.own_money, id],
        )?;
        first = first.min(id);
    }
    audit(
        &tx,
        "save_receipt_items",
        "expense",
        Some(expense_id),
        Some(json!({ "items": old })),
        Some(serde_json::to_value(input)?),
    )?;
    tx.commit()?;
    Ok(first)
}

/// Takes every item of an expense off its receipt, before they are written
/// again.
pub(crate) fn ungroup(conn: &Connection, expense_id: i64) -> Res<()> {
    conn.execute(
        "UPDATE expense_receipt SET slip = NULL WHERE expense_id = ?1 AND slip IS NOT NULL",
        [expense_id],
    )?;
    Ok(())
}

/// Items with the same date and receipt number are one receipt. The form of a
/// reimbursement lists items only, so this is how it says so.
pub(crate) fn group_by_number(conn: &Connection, expense_id: i64) -> Res<()> {
    conn.execute(
        "UPDATE expense_receipt AS r SET slip = g.slip
           FROM (SELECT receipt_date, reference, ROW_NUMBER() OVER (ORDER BY min(id)) AS slip
                   FROM expense_receipt WHERE expense_id = ?1 AND reference IS NOT NULL
                  GROUP BY receipt_date, reference HAVING COUNT(*) > 1) g
          WHERE r.expense_id = ?1 AND r.receipt_date = g.receipt_date AND r.reference = g.reference",
        [expense_id],
    )?;
    Ok(())
}

/// Adds or corrects one item with its receipt's date and number, inside the caller's transaction.
pub(crate) fn write_receipt(conn: &Connection, expense_id: i64, input: &ReceiptInput) -> Res<i64> {
    parse_date("The receipt's date", &input.date)?;
    let particulars = required("What was bought", &input.particulars)?;
    if input.amount <= 0 {
        return Err(rule("The amount must be more than zero."));
    }
    if input.quantity_milli.is_some_and(|q| q <= 0) || input.unit_cost.is_some_and(|u| u < 0) {
        return Err(rule(
            "A quantity must be more than zero, and a unit cost can't be negative.",
        ));
    }
    let reference = clean(&input.reference);
    let before = match input.id {
        Some(id) => Some(snapshot(conn, expense_id, id)?),
        None => None,
    };
    if let (Some(id), Some(before)) = (input.id, &before) {
        let same = *before
            == json!({
                "expenseId": expense_id,
                "date": input.date,
                "reference": reference,
                "particulars": particulars,
                "quantityMilli": input.quantity_milli,
                "unitCost": input.unit_cost,
                "amount": input.amount,
            });
        if same {
            return Ok(id);
        }
        no_paper(conn, id)?;
    }
    let values = params![
        expense_id,
        input.date,
        reference,
        particulars,
        input.quantity_milli,
        input.unit_cost,
        input.amount,
        input.id,
        now()
    ];
    let id = match input.id {
        Some(id) => {
            conn.execute(
                "UPDATE expense_receipt SET receipt_date = ?2, reference = ?3, particulars = ?4,
                        quantity_milli = ?5, unit_cost = ?6, amount = ?7
                  WHERE id = ?8 AND expense_id = ?1 AND ?9 IS NOT NULL",
                values,
            )?;
            id
        }
        None => {
            conn.execute(
                "INSERT INTO expense_receipt (expense_id, receipt_date, reference, particulars,
                                              quantity_milli, unit_cost, amount, id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                values,
            )?;
            conn.last_insert_rowid()
        }
    };
    total(
        conn.prepare("SELECT amount FROM expense_receipt WHERE expense_id = ?1")?
            .query_map([expense_id], |r| r.get(0))?
            .collect::<Result<Vec<i64>, _>>()?,
    )?;
    let after = serde_json::to_value(input)?;
    audit(
        conn,
        "save_receipt",
        "expense_receipt",
        Some(id),
        before,
        Some(after),
    )?;
    Ok(id)
}

/// A receipt that a vendor signed a paper for stays as it was signed.
fn no_paper(conn: &Connection, receipt_id: i64) -> Res<()> {
    let number: Option<String> = conn.query_row(
        "SELECT d.number FROM expense_receipt r LEFT JOIN document d ON d.id = r.ar_document_id WHERE r.id = ?1",
        [receipt_id],
        |r| r.get(0),
    )?;
    match number {
        Some(n) => Err(rule(format!(
            "The vendor signed {n} for this. Void that Acknowledgement Receipt first."
        ))),
        None => Ok(()),
    }
}

/// Removes the whole receipt that an item is on.
pub fn delete_receipt(conn: &mut Connection, expense_id: i64, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    check_stage(&tx, expense_id, "released", LOCKED)?;
    for id in same_paper(&tx, expense_id, id)? {
        delete_receipt_row(&tx, expense_id, id)?;
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn delete_receipt_row(conn: &Connection, expense_id: i64, id: i64) -> Res<()> {
    let before = snapshot(conn, expense_id, id)?;
    no_paper(conn, id)?;
    conn.execute("DELETE FROM expense_receipt WHERE id = ?1", [id])?;
    audit(
        conn,
        "delete_receipt",
        "expense_receipt",
        Some(id),
        Some(before),
        None,
    )
}

fn snapshot(conn: &Connection, expense_id: i64, id: i64) -> Res<Value> {
    conn.query_row(
        "SELECT receipt_date, reference, particulars, quantity_milli, unit_cost, amount
           FROM expense_receipt WHERE id = ?1 AND expense_id = ?2",
        [id, expense_id],
        |r| {
            Ok(json!({
                "expenseId": expense_id,
                "date": r.get::<_, String>(0)?,
                "reference": r.get::<_, Option<String>>(1)?,
                "particulars": r.get::<_, String>(2)?,
                "quantityMilli": r.get::<_, Option<i64>>(3)?,
                "unitCost": r.get::<_, Option<i64>>(4)?,
                "amount": r.get::<_, i64>(5)?,
            }))
        },
    )
    .optional()?
    .ok_or_else(|| rule("That receipt does not exist."))
}

/// Marks the receipts complete. Unspent cash goes back to Cash on Hand and to
/// the funds it came from, with a numbered Cash Return Receipt. Returns that
/// receipt, or `None` when everything was spent. What was paid with someone's
/// own money gets a Reimbursement Expense Receipt for `paid_back_to`, or for
/// the payee when that is empty.
pub fn finish_receipts(
    conn: &mut Connection,
    store: &Store,
    expense_id: i64,
    date: &str,
    in_charge: &InCharge,
    paid_back_to: &Option<String>,
) -> Res<Option<Issued>> {
    let tx = conn.transaction()?;
    let x = check_stage(&tx, expense_id, "released", LOCKED)?;
    let row = load(&tx, expense_id, date)?;
    check_order("The release", &row.released_on, "The date", date)?;
    let additional = additional(&tx, expense_id)?;
    for a in &additional {
        match &a.released_on {
            Some(on) => check_order("The additional payment", on, "The date", date)?,
            None => {
                return Err(rule(
                    "An additional payment for this expense is not released yet. Release it or cancel it first.",
                ))
            }
        }
    }
    if row.spent == 0 {
        return Err(rule(
            "Record at least one receipt. If all the cash was given back, cancel the expense instead.",
        ));
    }
    if row.spent > row.released {
        return Err(rule(format!(
            "The receipts are {} more than the {} released. Prepare an additional payment for it, with a new resolution.",
            php(row.spent - row.released),
            php(row.released)
        )));
    }
    if row.spent < row.released && !additional.is_empty() {
        return Err(rule(format!(
            "The receipts are now {} less than what was paid. Correct them, or cancel the additional payment.",
            php(row.released - row.spent)
        )));
    }
    let own: Vec<Receipt> = receipts(&tx, &x)?
        .into_iter()
        .filter(|r| r.own_money)
        .collect();
    let own_total = total(own.iter().map(|r| r.amount))?;
    if own_total > x.total {
        return Err(rule(format!(
            "{} is marked as paid with someone's own money, but only {} was released to pay it back.",
            php(own_total),
            php(x.total)
        )));
    }
    let entry = postings::complete_receipts(&tx, expense_id, date, &now())?;
    let crr = if entry.is_some() {
        named(&tx, "treasurer", &in_charge.treasurer, "receives the cash")?;
        let sem = open_semester(&tx)?;
        let replaces = last_void(&tx, "CRR", "expenseId", expense_id)?;
        let crr = issue(&tx, store, "CRR", &sem, date, replaces, |number| {
            crr_data(&tx, &x, &row, number, date, in_charge)
        })?;
        tx.execute(
            "UPDATE expense SET crr_document_id = ?1 WHERE id = ?2",
            [crr.document_id, expense_id],
        )?;
        Some(crr)
    } else {
        None
    };
    let rer = if own.is_empty() {
        None
    } else {
        Some(papers::issue_own_rer(
            &tx,
            store,
            &x,
            &own,
            paid_back_to,
            date,
            in_charge,
        )?)
    };
    audit(
        &tx,
        "finish_receipts",
        "expense",
        Some(expense_id),
        None,
        Some(json!({
            "date": date,
            "spent": row.spent,
            "returned": row.released - row.spent,
            "entry": entry,
            "document": crr.as_ref().map(|c| c.document_id),
            "number": crr.as_ref().map(|c| &c.number),
            "reimbursed": own_total,
            "reimbursement": rer.as_ref().map(|r| &r.number),
        })),
    )?;
    tx.commit()?;
    Ok(crr)
}

/// Issues the liquidation report.
pub fn issue_report(
    conn: &mut Connection,
    store: &Store,
    expense_id: i64,
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    let tx = conn.transaction()?;
    let x = check_stage(
        &tx,
        expense_id,
        "receipts_in",
        "The report can be issued once the receipts are marked complete, and only once.",
    )?;
    let row = load(&tx, expense_id, date)?;
    let done = row.receipts_complete_on.as_deref().unwrap_or_default();
    check_order(
        "The day the receipts were completed",
        done,
        "The report's date",
        date,
    )?;
    for (role, deputy) in [
        ("auditor", &in_charge.auditor),
        ("president", &in_charge.president),
        ("adviser", &in_charge.adviser),
    ] {
        named(&tx, role, deputy, "signs the report")?;
    }
    let sem = open_semester(&tx)?;
    let replaces = last_void(&tx, "LR", "expenseId", expense_id)?;
    let lr = issue(&tx, store, "LR", &sem, date, replaces, |number| {
        lr_data(&tx, &x, &row, number, date, &sem.ay_label, in_charge)
    })?;
    tx.execute(
        "UPDATE expense SET lr_document_id = ?1 WHERE id = ?2",
        [lr.document_id, expense_id],
    )?;
    audit(
        &tx,
        "issue_lr",
        "expense",
        Some(expense_id),
        None,
        Some(json!({ "document": lr.document_id, "number": lr.number, "date": date })),
    )?;
    tx.commit()?;
    Ok(lr)
}

/// Records the meeting that adopted the report and closes the expense.
pub fn adopt_report(
    conn: &mut Connection,
    expense_id: i64,
    adopted_on: &str,
    today: &str,
) -> Res<()> {
    let tx = conn.transaction()?;
    check_stage(
        &tx,
        expense_id,
        "liquidated",
        "Only an issued report that is not yet adopted can be adopted.",
    )?;
    let row = load(&tx, expense_id, today)?;
    let issued = row.lr_issued_on.as_deref().unwrap_or_default();
    check_order("The report's date", issued, "The adoption date", adopted_on)?;
    check_order("The adoption", adopted_on, "The closing date", today)?;
    tx.execute(
        "UPDATE expense SET lr_adopted_on = ?1, closed_on = ?2 WHERE id = ?3",
        params![adopted_on, today, expense_id],
    )?;
    let mut closeout = Vec::new();
    let extra = additional(&tx, expense_id)?;
    for id in std::iter::once(expense_id).chain(extra.iter().map(|a| a.expense_id)) {
        closeout.extend(postings::close_out(&tx, id, today, &now())?);
    }
    audit(
        &tx,
        "adopt_lr",
        "expense",
        Some(expense_id),
        None,
        Some(json!({ "adoptedOn": adopted_on, "closedOn": today, "closeout": closeout })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Opens the receipts again to fix a mistake found before the report was
/// adopted. The report, the Cash Return Receipt and the receipt for own money
/// paid back become void, their numbers stay used, and the cash return is reversed. The receipts of a reimbursement
/// were paid as they are, so only its report is taken back.
pub fn reopen(
    conn: &mut Connection,
    expense_id: i64,
    date: &str,
    reason: &str,
    by: &str,
) -> Res<()> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let row = load(&tx, expense_id, date)?;
    if !["receipts_in", "liquidated"].contains(&row.stage.as_str()) {
        return Err(rule(
            "Only receipts that are complete, with a report not yet adopted, can be opened again.",
        ));
    }
    let reimburses = row.kind == "reimbursement";
    if reimburses && row.lr_document_id.is_none() {
        return Err(rule(
            "These receipts were paid by the DV. To correct them, cancel the DV on the expense's page.",
        ));
    }
    let last = row
        .lr_issued_on
        .as_deref()
        .or(row.receipts_complete_on.as_deref());
    check_order("The last step", last.unwrap_or_default(), "The date", date)?;
    // The RER of a reimbursement belongs to its release, so it stands.
    let rer = if reimburses {
        None
    } else {
        expenses::load(&tx, expense_id)?.rer_document_id
    };
    // The link goes first: a report's receipts are locked while it stands.
    tx.execute(
        "UPDATE expense SET lr_document_id = NULL, crr_document_id = NULL,
                receipts_complete_on = CASE WHEN ?2 THEN receipts_complete_on END,
                rer_document_id = CASE WHEN ?2 THEN rer_document_id END
          WHERE id = ?1",
        params![expense_id, reimburses],
    )?;
    for document in [row.lr_document_id, row.crr_document_id, rer]
        .into_iter()
        .flatten()
    {
        tx.execute(
            "UPDATE document SET status = 'void', voided_on = ?1, void_reason = ?2 WHERE id = ?3",
            params![date, reason, document],
        )?;
    }
    let entry: Option<i64> = tx
        .query_row(
            "SELECT e.id FROM journal_entry e WHERE e.expense_id = ?1 AND e.kind = 'cash_return'
                AND NOT EXISTS (SELECT 1 FROM journal_entry r WHERE r.reverses_entry_id = e.id)",
            [expense_id],
            |r| r.get(0),
        )
        .optional()?;
    let reversal = match entry {
        Some(e) => Some(postings::reverse_entry(&tx, e, date, &reason, &by, &now())?),
        None => None,
    };
    audit(
        &tx,
        "reopen_receipts",
        "expense",
        Some(expense_id),
        Some(json!({ "report": row.lr_number, "cashReturn": row.crr_number })),
        Some(json!({ "date": date, "reason": reason, "recordedBy": by, "reversal": reversal })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Someone must be named for each signature.
pub(crate) fn named(conn: &Connection, role: &str, deputy: &Option<String>, does: &str) -> Res<()> {
    let set: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM officer o JOIN semester s ON s.academic_year_id = o.academic_year_id
                         WHERE s.status = 'open' AND o.role_key = ?1)",
        [role],
        |r| r.get(0),
    )?;
    if set || clean(deputy).is_some() {
        return Ok(());
    }
    Err(rule(format!(
        "The {role} {does}, but no name is set in Settings."
    )))
}

/// The document that a new one of the same record redoes. `key` names the
/// record in the document's data.
pub(crate) fn last_void(
    tx: &Transaction,
    doc_type: &str,
    key: &str,
    record: i64,
) -> Res<Option<i64>> {
    Ok(tx
        .query_row(
            "SELECT id FROM document d WHERE doc_type = ?1 AND status = 'void'
                AND json_extract(data_json, '$.' || ?2) = ?3
                AND NOT EXISTS (SELECT 1 FROM document n WHERE n.replaces_document_id = d.id)
              ORDER BY id DESC LIMIT 1",
            params![doc_type, key, record],
            |r| r.get(0),
        )
        .optional()?)
}

pub(crate) fn proponent(x: &Expense) -> Value {
    json!({ "name": x.payee_name, "title": x.payee_position.as_deref().unwrap_or("Proponent") })
}

fn fund_rows(conn: &Connection, x: &Expense, back: i64) -> Res<Vec<Value>> {
    Ok(fund_use(conn, x, back)?
        .iter()
        .map(|f| {
            json!({
                "fund": f.fund,
                "released": php(f.released),
                "spent": php(f.released - f.returned),
                "returned": php(f.returned),
            })
        })
        .collect())
}

fn crr_data(
    conn: &Connection,
    x: &Expense,
    row: &Liquidation,
    number: &str,
    date: &str,
    in_charge: &InCharge,
) -> Res<Value> {
    let back = row.released - row.spent;
    Ok(json!({
        "expenseId": x.id,
        "number": number,
        "date": long_date(date),
        "payee": x.payee_name,
        "project": x.project,
        "dvNumber": row.dv_number,
        "released": php(row.released),
        "spent": php(row.spent),
        "returned": php(back),
        "words": in_words(back),
        "funds": fund_rows(conn, x, back)?,
        "signatories": {
            "released": proponent(x),
            "received": signatory(conn, "treasurer", &in_charge.treasurer)?,
        },
        "letterhead": letterhead(conn)?,
    }))
}

/// The items of a report under the budget lines they were spent on, in the
/// order of the budget. One numbered entry is what one receipt has there.
fn report_groups(conn: &Connection, x: &Expense) -> Res<Vec<Value>> {
    let receipts = receipts(conn, x)?;
    let lines = budget_use(conn, x.id)?;
    let budgeted = receipts.iter().any(|r| r.line_id.is_some());
    let mut number = 0;
    let mut groups = Vec::new();
    for (line, heading) in lines
        .iter()
        .map(|l| (Some(l.line_id), Some(l.particulars.as_str())))
        .chain([(None, budgeted.then_some("Not in the budget"))])
    {
        let items: Vec<&Receipt> = receipts.iter().filter(|r| r.line_id == line).collect();
        let entries: Vec<Value> = items
            .chunk_by(|a, b| a.paper == b.paper)
            .map(|paper| {
                number += 1;
                let items: Vec<Value> = paper
                    .iter()
                    .map(|r| {
                        json!({
                            "particulars": r.particulars,
                            "quantity": r.quantity_milli.map(quantity),
                            "unitCost": r.unit_cost.map(plain),
                            "amount": plain(r.amount),
                        })
                    })
                    .collect();
                json!({
                    "number": number,
                    "date": short_date(&paper[0].date),
                    "reference": paper[0].reference.as_ref().or(paper[0].ar_number.as_ref()),
                    "items": items,
                })
            })
            .collect();
        if !entries.is_empty() {
            groups.push(json!({ "heading": heading, "entries": entries }));
        }
    }
    Ok(groups)
}

/// An amount in a column that already says it is in pesos.
fn plain(centavos: i64) -> String {
    php(centavos).replacen("PHP ", "", 1)
}

fn lr_data(
    conn: &Connection,
    x: &Expense,
    row: &Liquidation,
    number: &str,
    date: &str,
    ay_label: &str,
    in_charge: &InCharge,
) -> Res<Value> {
    let back = row.released - row.spent;
    let activity = match (&x.activity_starts_on, &x.activity_ends_on) {
        (Some(a), Some(b)) if a != b => Some(format!("{} to {}", long_date(a), long_date(b))),
        (Some(a), _) | (None, Some(a)) => Some(long_date(a)),
        _ => None,
    };
    // Every fund of every payment, and what was paid back to someone.
    let mut inflows = Vec::new();
    let mut paid_back = Vec::new();
    let mut payment = |x: &Expense, amount: i64| {
        for s in &x.shares {
            inflows.push(json!({
                "fund": s.fund,
                "date": x.released_on.as_deref().map(long_date),
                "reference": x.dv_number,
                "amount": php(s.amount),
            }));
        }
        if let Some(n) = &x.rer_number {
            paid_back.push(json!({ "number": n, "amount": php(amount) }));
        }
    };
    let own = if x.kind == "reimbursement" {
        x.total
    } else {
        conn.query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_id = ?1 AND own_money = 1",
            [x.id],
            |r| r.get(0),
        )?
    };
    payment(x, own);
    for a in additional(conn, x.id)? {
        payment(&expenses::load(conn, a.expense_id)?, a.amount);
    }
    let short_code: String = conn.query_row("SELECT short_code FROM org", [], |r| r.get(0))?;
    let proponents: Vec<&str> = std::iter::once(x.payee_name.as_str())
        .chain(x.other_proponents.iter().flat_map(|n| n.lines()))
        .collect();
    Ok(json!({
        "expenseId": x.id,
        "number": number,
        "date": long_date(date),
        "shortCode": short_code,
        "proponents": proponents,
        "project": x.project,
        "activity": activity,
        "resolution": x.resolution.as_ref().map(|r| format!("Resolution No. {r}, s. {ay_label}")),
        "inflows": inflows,
        "groups": report_groups(conn, x)?,
        "released": php(row.released),
        "spent": php(row.spent),
        "paidBack": paid_back,
        "returned": php(back),
        "crrNumber": row.crr_number,
        "funds": fund_rows(conn, x, back)?,
        "signatories": {
            "certified": proponent(x),
            "checked": signatory(conn, "auditor", &in_charge.auditor)?,
            "approved": signatory(conn, "president", &in_charge.president)?,
            "noted": signatory(conn, "adviser", &in_charge.adviser)?,
        },
        "letterhead": letterhead(conn)?,
    }))
}
