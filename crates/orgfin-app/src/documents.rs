// SPDX-License-Identifier: GPL-3.0-or-later
//! Issuing documents: number, data snapshot and PDF in one transaction.

use std::path::{Path, PathBuf};

use orgfin_db::{ledger, numbering};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::common::{audit, check_order, clean, internal, now, open_semester, rule, Res, Semester};
use crate::expenses::{self, Expense};
use crate::render::{self, PACK, PACK_VERSION};
use crate::settings::page_setup;
use crate::store::Store;
use crate::text::{in_words, long_date, php, quantity};

/// Someone signing in an absent officer's place, printed as "for the
/// Treasurer". Empty means the officer signs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InCharge {
    pub treasurer: Option<String>,
    pub president: Option<String>,
    pub adviser: Option<String>,
    pub auditor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issued {
    pub document_id: i64,
    pub number: String,
}

/// Issues the DV: refuses unless every charged fund can cover its share,
/// takes the next number, freezes what is printed, renders the PDF and
/// attaches it. Nothing is kept if any step fails, so no number is skipped.
pub fn issue_dv(
    conn: &mut Connection,
    store: &Store,
    expense_id: i64,
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let x = expenses::load(&tx, expense_id)?;
    if !["proposed", "approved"].contains(&x.stage.as_str()) {
        return Err(rule("This expense already has a DV."));
    }
    let ready = expenses::readiness(&tx, &x)?;
    if !ready.blocks.is_empty() {
        return Err(rule(ready.blocks.join(" ")));
    }
    ledger::check_dv_cash(&tx, expense_id)?;
    let adopted: String = tx.query_row(
        "SELECT adopted_on FROM resolution WHERE id = ?1",
        [x.resolution_id],
        |r| r.get(0),
    )?;
    check_order("The resolution's adoption", &adopted, "The DV date", date)?;
    if let Some(last) = x.receipts.iter().map(|r| r.date.as_str()).max() {
        check_order("The last receipt", last, "The DV date", date)?;
    }

    let replaces: Option<i64> = tx
        .query_row(
            "SELECT o.dv_document_id FROM expense x JOIN expense o ON o.id = x.replaces_expense_id WHERE x.id = ?1",
            [expense_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let dv = issue(&tx, store, "DV", &sem, date, replaces, |number| {
        dv_data(&tx, &x, number, date, &sem.ay_label, in_charge)
    })?;
    tx.execute(
        "UPDATE expense SET dv_document_id = ?1 WHERE id = ?2",
        [dv.document_id, expense_id],
    )?;
    audit(
        &tx,
        "issue_dv",
        "expense",
        Some(expense_id),
        None,
        Some(json!({ "document": dv.document_id, "number": dv.number, "date": date })),
    )?;
    tx.commit()?;
    Ok(dv)
}

/// The template that lays out a kind of document.
fn template(doc_type: &str) -> Res<&'static str> {
    match doc_type {
        "DV" => Ok("dv"),
        "LR" => Ok("lr"),
        "CRR" => Ok("crr"),
        "RER" => Ok("rer"),
        "AR" => Ok("ar"),
        "PCV" => Ok("pcv"),
        "PN" | "PNF" => Ok("pn"),
        "FC" => Ok("clearance"),
        "SA" => Ok("statement"),
        "SOC" => Ok("soc"),
        "SCF" => Ok("cashflow"),
        "FM" => Ok("movement"),
        "DP" => Ok("plan"),
        "MR" => Ok("meeting"),
        "MPN" => Ok("notice"),
        "TR" => Ok("turnover"),
        other => Err(internal(format!("no template for {other}"))),
    }
}

/// Takes the next number, freezes what `data` says is printed, renders the
/// PDF and stores all of it. Runs inside the caller's transaction, so a
/// failure leaves no gap in the numbers.
pub(crate) fn issue(
    tx: &Transaction,
    store: &Store,
    doc_type: &str,
    sem: &Semester,
    date: &str,
    replaces: Option<i64>,
    data: impl FnOnce(&str) -> Res<Value>,
) -> Res<Issued> {
    let n = numbering::next_number(tx, doc_type, &sem.ay_code, date)?;
    let data = data(&n.number)?;
    let pdf = render::render(tx, store, template(doc_type)?, &data)?;
    let attachment = store.attach(tx, &format!("{}.pdf", n.number), "application/pdf", &pdf)?;
    tx.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, replaces_document_id, data_json,
                               template_pack, template_version, pdf_attachment_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            doc_type,
            n.number,
            n.period_key,
            n.seq,
            date,
            replaces,
            data.to_string(),
            PACK,
            PACK_VERSION,
            attachment,
            now()
        ],
    )?;
    Ok(Issued {
        document_id: tx.last_insert_rowid(),
        number: n.number,
    })
}

/// Who holds an office in the school year that is shown, and the title to
/// print. A paper about a closed semester names the officers of that year.
pub(crate) fn officer(conn: &Connection, role: &str) -> Res<(Option<String>, String)> {
    let sem = open_semester(conn)?;
    Ok(conn.query_row(
        "SELECT o.full_name, COALESCE(o.printed_title, g.short_code || ' ' || k.title)
           FROM officer_role k JOIN org g
           LEFT JOIN officer o ON o.role_key = k.key AND o.academic_year_id = ?2
          WHERE k.key = ?1",
        params![role, sem.ay_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Name and printed title of an officer, or of whoever signs in their place.
pub(crate) fn signatory(conn: &Connection, role: &str, deputy: &Option<String>) -> Res<Value> {
    // The title prints even when nobody holds the office and a deputy signs.
    let (name, title) = officer(conn, role)?;
    Ok(match clean(deputy) {
        Some(d) => json!({ "name": d, "title": format!("for the {title}") }),
        None => json!({ "name": name.unwrap_or_default(), "title": title }),
    })
}

/// Marks a paper void, never before the day it was issued.
pub(crate) fn void(conn: &Connection, document: i64, date: &str, reason: &str) -> Res<()> {
    conn.execute(
        "UPDATE document SET status = 'void', voided_on = max(?2, issued_on), void_reason = ?3
          WHERE id = ?1 AND status <> 'void'",
        params![document, date, reason],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voucher {
    pub document_id: i64,
    pub expense_id: i64,
    pub number: String,
    pub date: String,
    pub payee: String,
    pub project: String,
    pub resolution: Option<String>,
    pub total: i64,
    /// `to_sign`, `to_release`, `released` or `void`.
    pub status: String,
    pub voided_on: Option<String>,
    pub void_reason: Option<String>,
}

/// Every DV of the open semester, void ones included, newest first.
pub fn list_vouchers(conn: &Connection) -> Res<Vec<Voucher>> {
    let sem = open_semester(conn)?;
    let rows = conn
        .prepare(
            "SELECT d.id, x.id, d.number, d.issued_on, x.payee_name, p.name, r.number,
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_line WHERE expense_id = x.id),
                    CASE WHEN d.status = 'void' THEN 'void'
                         WHEN x.released_on IS NOT NULL THEN 'released'
                         WHEN x.dv_signed_on IS NOT NULL THEN 'to_release'
                         ELSE 'to_sign' END,
                    d.voided_on, d.void_reason
               FROM document d JOIN expense x ON x.dv_document_id = d.id
               JOIN project p ON p.id = x.project_id
               LEFT JOIN resolution r ON r.id = x.resolution_id
              WHERE p.semester_id = ?1 ORDER BY d.id DESC",
        )?
        .query_map([sem.id], |r| {
            Ok(Voucher {
                document_id: r.get(0)?,
                expense_id: r.get(1)?,
                number: r.get(2)?,
                date: r.get(3)?,
                payee: r.get(4)?,
                project: r.get(5)?,
                resolution: r.get(6)?,
                total: r.get(7)?,
                status: r.get(8)?,
                voided_on: r.get(9)?,
                void_reason: r.get(10)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// A DV as it would print now, marked as a draft. Nothing is saved and no
/// number is taken.
pub fn preview_dv(
    conn: &mut Connection,
    store: &Store,
    expense_id: i64,
    date: &str,
    in_charge: &InCharge,
) -> Res<Vec<u8>> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let x = expenses::load(&tx, expense_id)?;
    let mut data = dv_data(&tx, &x, "DRAFT", date, &sem.ay_label, in_charge)?;
    data["draft"] = json!(true);
    render::render(&tx, store, "dv", &data)
}

/// Everything the DV prints. Stored with the document, so a reprint never
/// reads live data.
fn dv_data(
    conn: &Connection,
    x: &Expense,
    number: &str,
    date: &str,
    ay_label: &str,
    in_charge: &InCharge,
) -> Res<Value> {
    let mut reference = Vec::new();
    if let Some(p) = &x.proposal_no {
        reference.push(format!("Project Proposal {p}"));
    }
    if let Some(r) = &x.resolution {
        reference.push(format!("Resolution No. {r}, s. {ay_label}"));
    }
    if let Some(dv) = &x.parent_dv {
        reference.push(format!("Additional to DV No. {dv}"));
    }
    let lines: Vec<Value> = x
        .lines
        .iter()
        .map(|l| {
            let mut text = l.particulars.clone();
            if let (Some(q), Some(u)) = (l.quantity_milli, l.unit_cost) {
                text = format!("{text} ({} @ {})", quantity(q), php(u));
            }
            json!({ "particulars": text, "amount": php(l.amount) })
        })
        .collect();
    let shares: Vec<Value> = x
        .shares
        .iter()
        .map(|s| {
            json!({
                "fund": s.fund,
                "amount": php(s.amount),
                "after": php(s.balance - s.amount),
                "centavos": s.amount,
            })
        })
        .collect();
    let receipt_days: i64 = conn.query_row("SELECT receipt_due_days FROM org", [], |r| r.get(0))?;
    Ok(json!({
        "draft": false,
        "kind": x.kind,
        "number": number,
        "date": long_date(date),
        "fundSource": match x.shares.as_slice() {
            [one] => one.fund.clone(),
            _ => "Several funds, see charging below".to_owned(),
        },
        "payee": x.payee_name,
        "position": x.payee_position,
        "purpose": x.purpose,
        "project": x.project,
        "reference": reference.join("; "),
        "lines": lines,
        "total": php(x.total),
        "totalCentavos": x.total,
        "words": in_words(x.total),
        "shares": shares,
        "signatories": {
            "prepared": signatory(conn, "treasurer", &in_charge.treasurer)?,
            "recommending": signatory(conn, "president", &in_charge.president)?,
            "approved": signatory(conn, "adviser", &in_charge.adviser)?,
        },
        "receiptDueDays": receipt_days,
        "letterhead": letterhead(conn)?,
    }))
}

/// Organization lines, paper and letterhead images, as ids of stored files.
pub(crate) fn letterhead(conn: &Connection) -> Res<Value> {
    let (page, [header, footer, background]) = page_setup(conn, "DV")?;
    let (org, logo) = conn.query_row(
        "SELECT name, parent_unit, institution, contact, logo_attachment_id FROM org",
        [],
        |r| {
            let org = json!({
                "name": r.get::<_, String>(0)?,
                "unit": r.get::<_, Option<String>>(1)?,
                "institution": r.get::<_, Option<String>>(2)?,
                "contact": r.get::<_, Option<String>>(3)?,
            });
            Ok((org, r.get::<_, Option<i64>>(4)?))
        },
    )?;
    Ok(json!({
        "org": org,
        "page": page,
        "images": { "logo": logo, "header": header, "footer": footer, "background": background },
    }))
}

/// The stored PDF of an issued document. If the file went missing it is
/// rendered again from the snapshot into a temporary copy.
pub fn document_pdf(
    conn: &Connection,
    store: &Store,
    document_id: i64,
) -> Res<(String, Option<PathBuf>, Vec<u8>)> {
    let (number, doc_type, data, attachment): (String, String, String, Option<i64>) = conn
        .query_row(
            "SELECT number, doc_type, data_json, pdf_attachment_id FROM document WHERE id = ?1",
            [document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That document does not exist."))?;
    if let Some(id) = attachment {
        if let Ok((path, bytes)) = store.read(conn, id) {
            return Ok((number, Some(path), bytes));
        }
    }
    let data: Value = serde_json::from_str(&data)?;
    // Reports from before the first beta hold a flat list of receipts.
    let layout = match template(&doc_type)? {
        "lr" if data.get("groups").is_none() => "lr-alpha",
        other => other,
    };
    let pdf = render::render(conn, store, layout, &data)?;
    Ok((number, None, pdf))
}

/// Saves a copy of an issued document's PDF where the treasurer chose.
pub fn export_document(conn: &Connection, store: &Store, document_id: i64, to: &Path) -> Res<()> {
    let (_, _, bytes) = document_pdf(conn, store, document_id)?;
    crate::store::write_new(to, &bytes)
}
