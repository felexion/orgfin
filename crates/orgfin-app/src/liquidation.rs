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
use crate::store::Store;
use crate::text::{in_words, long_date, php, quantity};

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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: i64,
    pub date: String,
    pub reference: Option<String>,
    pub particulars: String,
    pub quantity_milli: Option<i64>,
    pub unit_cost: Option<i64>,
    pub amount: i64,
    /// What looks wrong. The treasurer may go on.
    pub flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Liquidation {
    pub expense_id: i64,
    /// `released`, `receipts_in`, `liquidated` or `closed`.
    pub stage: String,
    pub project: String,
    pub payee: String,
    pub dv_number: String,
    pub released_on: String,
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
pub struct FundUse {
    pub fund: String,
    pub released: i64,
    pub returned: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiquidationDetail {
    #[serde(flatten)]
    pub row: Liquidation,
    pub activity_starts_on: Option<String>,
    pub activity_ends_on: Option<String>,
    pub receipts: Vec<Receipt>,
    /// How the excess goes back to each fund.
    pub funds: Vec<FundUse>,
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
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_line WHERE expense_id = x.id),
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_id = x.id),
                    max(COALESCE(x.activity_ends_on, x.released_on), x.released_on),
                    x.receipts_complete_on, x.crr_document_id, c.number, x.lr_document_id, l.number,
                    l.issued_on, x.lr_adopted_on, x.closed_on
               FROM expense x
               JOIN expense_status s ON s.expense_id = x.id
               JOIN project p ON p.id = x.project_id
               JOIN document d ON d.id = x.dv_document_id
               LEFT JOIN document c ON c.id = x.crr_document_id
               LEFT JOIN document l ON l.id = x.lr_document_id
              WHERE s.stage IN ('released', 'receipts_in', 'liquidated', 'closed') AND {filter}"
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
        funds: fund_use(&x, row.released - row.spent)?,
        activity_starts_on: x.activity_starts_on,
        activity_ends_on: x.activity_ends_on,
        row,
    })
}

/// The same split the cash return posts: in proportion to each fund's share.
fn fund_use(x: &Expense, back: i64) -> Res<Vec<FundUse>> {
    let weights: Vec<i64> = x.shares.iter().map(|s| s.amount).collect();
    let split = rules::pro_rata(back.max(0), &weights)
        .ok_or_else(|| rule("This expense has no fund shares."))?;
    Ok(x.shares
        .iter()
        .zip(split)
        .map(|(s, returned)| FundUse {
            fund: s.fund.clone(),
            released: s.amount,
            returned,
        })
        .collect())
}

fn receipts(conn: &Connection, x: &Expense) -> Res<Vec<Receipt>> {
    let mut rows: Vec<Receipt> = conn
        .prepare(
            "SELECT id, receipt_date, reference, particulars, quantity_milli, unit_cost, amount
               FROM expense_receipt WHERE expense_id = ?1 ORDER BY receipt_date, id",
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
                flags: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    for r in &mut rows {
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

pub fn save_receipt(conn: &mut Connection, input: &ReceiptInput) -> Res<i64> {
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
    let tx = conn.transaction()?;
    check_stage(&tx, input.expense_id, "released", LOCKED)?;
    let before = match input.id {
        Some(id) => Some(snapshot(&tx, input.expense_id, id)?),
        None => None,
    };
    let values = params![
        input.expense_id,
        input.date,
        clean(&input.reference),
        particulars,
        input.quantity_milli,
        input.unit_cost,
        input.amount,
        input.id,
        now()
    ];
    let id = match input.id {
        Some(id) => {
            tx.execute(
                "UPDATE expense_receipt SET receipt_date = ?2, reference = ?3, particulars = ?4,
                        quantity_milli = ?5, unit_cost = ?6, amount = ?7
                  WHERE id = ?8 AND expense_id = ?1 AND ?9 IS NOT NULL",
                values,
            )?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO expense_receipt (expense_id, receipt_date, reference, particulars,
                                              quantity_milli, unit_cost, amount, id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                values,
            )?;
            tx.last_insert_rowid()
        }
    };
    total(
        tx.prepare("SELECT amount FROM expense_receipt WHERE expense_id = ?1")?
            .query_map([input.expense_id], |r| r.get(0))?
            .collect::<Result<Vec<i64>, _>>()?,
    )?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "save_receipt",
        "expense_receipt",
        Some(id),
        before,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

pub fn delete_receipt(conn: &mut Connection, expense_id: i64, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    check_stage(&tx, expense_id, "released", LOCKED)?;
    let before = snapshot(&tx, expense_id, id)?;
    tx.execute("DELETE FROM expense_receipt WHERE id = ?1", [id])?;
    audit(
        &tx,
        "delete_receipt",
        "expense_receipt",
        Some(id),
        Some(before),
        None,
    )?;
    tx.commit()?;
    Ok(())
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
/// receipt, or `None` when everything was spent.
pub fn finish_receipts(
    conn: &mut Connection,
    store: &Store,
    expense_id: i64,
    date: &str,
    in_charge: &InCharge,
) -> Res<Option<Issued>> {
    let tx = conn.transaction()?;
    let x = check_stage(&tx, expense_id, "released", LOCKED)?;
    let row = load(&tx, expense_id, date)?;
    check_order("The release", &row.released_on, "The date", date)?;
    if row.spent == 0 {
        return Err(rule(
            "Record at least one receipt. If all the cash was given back, cancel the expense instead.",
        ));
    }
    if row.spent > row.released {
        return Err(rule(format!(
            "The receipts are {} more than the {} released. OrgFin can't record spending above the release yet.",
            php(row.spent - row.released),
            php(row.released)
        )));
    }
    let entry = postings::complete_receipts(&tx, expense_id, date, &now())?;
    let crr = if entry.is_some() {
        named(&tx, "treasurer", &in_charge.treasurer, "receives the cash")?;
        let sem = open_semester(&tx)?;
        let replaces = last_void(&tx, "CRR", expense_id)?;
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
    let replaces = last_void(&tx, "LR", expense_id)?;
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
    let closeout = postings::close_out(&tx, expense_id, today, &now())?;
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
/// adopted. The report and the Cash Return Receipt become void, their numbers
/// stay used, and the cash return is reversed.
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
    let last = row
        .lr_issued_on
        .as_deref()
        .or(row.receipts_complete_on.as_deref());
    check_order("The last step", last.unwrap_or_default(), "The date", date)?;
    // The link goes first: a report's receipts are locked while it stands.
    tx.execute(
        "UPDATE expense SET lr_document_id = NULL, crr_document_id = NULL, receipts_complete_on = NULL
          WHERE id = ?1",
        [expense_id],
    )?;
    for document in [row.lr_document_id, row.crr_document_id]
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
fn named(conn: &Connection, role: &str, deputy: &Option<String>, does: &str) -> Res<()> {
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

/// The document that a new one of the same expense redoes.
fn last_void(tx: &Transaction, doc_type: &str, expense_id: i64) -> Res<Option<i64>> {
    Ok(tx
        .query_row(
            "SELECT id FROM document WHERE doc_type = ?1 AND status = 'void'
                AND json_extract(data_json, '$.expenseId') = ?2 ORDER BY id DESC LIMIT 1",
            params![doc_type, expense_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn proponent(x: &Expense) -> Value {
    json!({ "name": x.payee_name, "title": x.payee_position.as_deref().unwrap_or("Proponent") })
}

fn fund_rows(x: &Expense, back: i64) -> Res<Vec<Value>> {
    Ok(fund_use(x, back)?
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
        "funds": fund_rows(x, back)?,
        "signatories": {
            "released": proponent(x),
            "received": signatory(conn, "treasurer", &in_charge.treasurer)?,
        },
        "letterhead": letterhead(conn)?,
    }))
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
    let receipts: Vec<Value> = receipts(conn, x)?
        .iter()
        .map(|r| {
            json!({
                "date": long_date(&r.date),
                "reference": r.reference,
                "particulars": r.particulars,
                "quantity": r.quantity_milli.map(quantity),
                "unitCost": r.unit_cost.map(php),
                "amount": php(r.amount),
            })
        })
        .collect();
    let activity = match (&x.activity_starts_on, &x.activity_ends_on) {
        (Some(a), Some(b)) if a != b => Some(format!("{} to {}", long_date(a), long_date(b))),
        (Some(a), _) | (None, Some(a)) => Some(long_date(a)),
        _ => None,
    };
    Ok(json!({
        "expenseId": x.id,
        "number": number,
        "date": long_date(date),
        "payee": x.payee_name,
        "position": x.payee_position,
        "project": x.project,
        "purpose": x.purpose,
        "activity": activity,
        "resolution": x.resolution.as_ref().map(|r| format!("Resolution No. {r}, s. {ay_label}")),
        "dvNumber": row.dv_number,
        "releasedOn": long_date(&row.released_on),
        "receipts": receipts,
        "released": php(row.released),
        "spent": php(row.spent),
        "returned": php(back),
        "crrNumber": row.crr_number,
        "funds": fund_rows(x, back)?,
        "signatories": {
            "certified": proponent(x),
            "checked": signatory(conn, "auditor", &in_charge.auditor)?,
            "approved": signatory(conn, "president", &in_charge.president)?,
            "noted": signatory(conn, "adviser", &in_charge.adviser)?,
        },
        "letterhead": letterhead(conn)?,
    }))
}
