// SPDX-License-Identifier: GPL-3.0-or-later
//! The two receipts that OrgFin makes itself: the Reimbursement Expense
//! Receipt, signed by someone who is paid back, and the Acknowledgement
//! Receipt, signed by a vendor who can't issue an official one.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Value};

use crate::common::{audit, check_order, clean, open_semester, required, rule, total, Res};
use crate::documents::{issue, letterhead, signatory, InCharge, Issued};
use crate::expenses::{self, Expense};
use crate::liquidation::{self, last_void, named, proponent, Receipt, SAME_PAPER};
use crate::store::Store;
use crate::text::{in_words, long_date, php};

/// Issues the RER of a reimbursement or an additional payment that was just
/// released, inside the release's transaction.
pub(crate) fn issue_rer(
    tx: &Transaction,
    store: &Store,
    x: &Expense,
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    named(tx, "treasurer", &in_charge.treasurer, "signs the receipt")?;
    let sem = open_semester(tx)?;
    let replaces: Option<i64> = tx
        .query_row(
            "SELECT o.rer_document_id FROM expense x JOIN expense o ON o.id = x.replaces_expense_id WHERE x.id = ?1",
            [x.id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let rer = issue(tx, store, "RER", &sem, date, replaces, |number| {
        rer_data(tx, x, number, date, &sem.ay_label, in_charge)
    })?;
    tx.execute(
        "UPDATE expense SET rer_document_id = ?1 WHERE id = ?2",
        [rer.document_id, x.id],
    )?;
    Ok(rer)
}

/// Issues the RER of what someone paid with their own money and got back from
/// the released cash, inside the transaction that completes the receipts. No
/// cash moves in the books: it left with the release.
pub(crate) fn issue_own_rer(
    tx: &Transaction,
    store: &Store,
    x: &Expense,
    paid: &[Receipt],
    to: &Option<String>,
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    named(tx, "treasurer", &in_charge.treasurer, "signs the receipt")?;
    let sem = open_semester(tx)?;
    let replaces = last_void(tx, "RER", "expenseId", x.id)?;
    let amount = total(paid.iter().map(|r| r.amount))?;
    let other = clean(to).filter(|name| *name != x.payee_name);
    let rer = issue(tx, store, "RER", &sem, date, replaces, |number| {
        let mut data = rer_data(tx, x, number, date, &sem.ay_label, in_charge)?;
        data["receipts"] = paid_rows(paid);
        data["total"] = json!(php(amount));
        data["words"] = json!(in_words(amount));
        data["funds"] = json!([]);
        data["fromRelease"] = json!(true);
        if let Some(name) = &other {
            data["payee"] = json!(name);
            data["position"] = Value::Null;
            data["signatories"]["received"] = json!({ "name": name, "title": "Paid back" });
        }
        Ok(data)
    })?;
    tx.execute(
        "UPDATE expense SET rer_document_id = ?1 WHERE id = ?2",
        [rer.document_id, x.id],
    )?;
    Ok(rer)
}

fn paid_rows(receipts: &[Receipt]) -> Value {
    receipts
        .iter()
        .map(|r| {
            json!({
                "date": long_date(&r.date),
                "reference": r.reference.as_ref().or(r.ar_number.as_ref()),
                "particulars": r.particulars,
                "amount": php(r.amount),
            })
        })
        .collect()
}

fn rer_data(
    conn: &Connection,
    x: &Expense,
    number: &str,
    date: &str,
    ay_label: &str,
    in_charge: &InCharge,
) -> Res<Value> {
    // An additional payment covers part of the receipts, so it lists how its
    // amount was reached instead.
    let (paid, over) = match x.parent_id {
        Some(parent) => {
            let spent = liquidation::spent(conn, parent)?;
            let over = json!({
                "dvNumber": x.parent_dv,
                "spent": php(spent),
                "released": php(spent - x.total),
            });
            (json!([]), Some(over))
        }
        None => (paid_rows(&x.receipts), None),
    };
    let funds: Vec<Value> = x
        .shares
        .iter()
        .map(|s| json!({ "fund": s.fund, "amount": php(s.amount) }))
        .collect();
    Ok(json!({
        "expenseId": x.id,
        "number": number,
        "date": long_date(date),
        "dvNumber": x.dv_number,
        "payee": x.payee_name,
        "position": x.payee_position,
        "project": x.project,
        "purpose": x.purpose,
        "resolution": x.resolution.as_ref().map(|r| format!("Resolution No. {r}, s. {ay_label}")),
        "receipts": paid,
        "over": over,
        "total": php(x.total),
        "words": in_words(x.total),
        "funds": funds,
        "signatories": {
            "received": proponent(x),
            "paid": signatory(conn, "treasurer", &in_charge.treasurer)?,
        },
        "letterhead": letterhead(conn)?,
    }))
}

/// A receipt with all its items, and the expense or petty cash voucher it
/// belongs to.
struct Line {
    /// Its first item, which names the receipt in the paper's data.
    id: i64,
    date: String,
    reference: Option<String>,
    particulars: String,
    amount: i64,
    document: Option<i64>,
    /// Who handed the money to the vendor.
    payer: Value,
    project: String,
    /// The DV or petty cash voucher, once it has a number.
    source: Option<String>,
}

fn line(conn: &Connection, receipt_id: i64) -> Res<Line> {
    let (expense, voucher, date, reference, particulars, amount, document, id) = conn
        .query_row(
            &format!(
                "SELECT max(expense_id), max(petty_cash_voucher_id), max(receipt_date), max(reference),
                        group_concat(particulars, '; ' ORDER BY id), SUM(amount), max(ar_document_id), min(id)
                   FROM expense_receipt WHERE id IN ({SAME_PAPER}) HAVING COUNT(*) > 0"
            ),
            [receipt_id],
            |r| {
                Ok((
                    r.get::<_, Option<i64>>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| rule("That receipt does not exist."))?;
    let (payer, project, source) = match (expense, voucher) {
        (Some(id), _) => {
            let x = expenses::load(conn, id)?;
            if ["liquidated", "closed", "cancelled"].contains(&x.stage.as_str()) {
                return Err(rule(
                    "The liquidation report is issued or the expense is cancelled, so its receipts can't change.",
                ));
            }
            (proponent(&x), x.project, x.dv_number)
        }
        (None, Some(id)) => {
            let (payee, number, void): (String, String, bool) = conn.query_row(
                "SELECT v.payee_name, d.number, d.status = 'void'
                   FROM petty_cash_voucher v JOIN document d ON d.id = v.document_id WHERE v.id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            if void {
                return Err(rule("This petty cash voucher is void."));
            }
            (
                json!({ "name": payee, "title": "Received the petty cash" }),
                "Petty Cash".to_owned(),
                Some(number),
            )
        }
        (None, None) => return Err(rule("That receipt does not exist.")),
    };
    Ok(Line {
        id,
        date,
        reference,
        particulars,
        amount,
        document,
        payer,
        project,
        source,
    })
}

/// Issues an Acknowledgement Receipt for something bought from `vendor`, who
/// can't issue an official receipt.
pub fn issue_ar(
    conn: &mut Connection,
    store: &Store,
    receipt_id: i64,
    vendor: &str,
    date: &str,
) -> Res<Issued> {
    let vendor = required("The name of the vendor", vendor)?;
    let tx = conn.transaction()?;
    let l = line(&tx, receipt_id)?;
    if l.document.is_some() {
        return Err(rule("This already has an Acknowledgement Receipt."));
    }
    if clean(&l.reference).is_some() {
        return Err(rule(
            "This has an official receipt number, so it needs no Acknowledgement Receipt.",
        ));
    }
    check_order("The purchase", &l.date, "The date", date)?;
    let sem = open_semester(&tx)?;
    let replaces = last_void(&tx, "AR", "receiptId", l.id)?;
    let ar = issue(&tx, store, "AR", &sem, date, replaces, |number| {
        Ok(json!({
            "receiptId": l.id,
            "number": number,
            "date": long_date(date),
            "vendor": vendor,
            "boughtOn": long_date(&l.date),
            "particulars": l.particulars,
            "project": l.project,
            "source": l.source,
            "amount": php(l.amount),
            "words": in_words(l.amount),
            "signatories": {
                "received": { "name": vendor, "title": "Vendor" },
                "paid": l.payer,
            },
            "letterhead": letterhead(&tx)?,
        }))
    })?;
    tx.execute(
        &format!("UPDATE expense_receipt SET vendor_name = ?2, ar_document_id = ?3 WHERE id IN ({SAME_PAPER})"),
        params![receipt_id, vendor, ar.document_id],
    )?;
    audit(
        &tx,
        "issue_ar",
        "expense_receipt",
        Some(receipt_id),
        None,
        Some(json!({ "document": ar.document_id, "number": ar.number, "vendor": vendor })),
    )?;
    tx.commit()?;
    Ok(ar)
}

/// Voids an Acknowledgement Receipt. Its number stays used, and the receipt
/// line can change again.
pub fn void_ar(conn: &mut Connection, receipt_id: i64, date: &str, reason: &str) -> Res<()> {
    let reason = required("A reason", reason)?;
    let tx = conn.transaction()?;
    let l = line(&tx, receipt_id)?;
    let document = l
        .document
        .ok_or_else(|| rule("This has no Acknowledgement Receipt."))?;
    let (number, issued): (String, String) = tx.query_row(
        "SELECT number, issued_on FROM document WHERE id = ?1",
        [document],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    check_order("The receipt's date", &issued, "The date", date)?;
    tx.execute(
        "UPDATE document SET status = 'void', voided_on = ?1, void_reason = ?2 WHERE id = ?3 AND status = 'issued'",
        params![date, reason, document],
    )?;
    tx.execute(
        &format!("UPDATE expense_receipt SET ar_document_id = NULL WHERE id IN ({SAME_PAPER})"),
        [receipt_id],
    )?;
    audit(
        &tx,
        "void_ar",
        "expense_receipt",
        Some(receipt_id),
        Some(json!({ "number": number })),
        Some(json!({ "date": date, "reason": reason })),
    )?;
    tx.commit()?;
    Ok(())
}
