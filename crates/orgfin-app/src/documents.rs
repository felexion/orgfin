// SPDX-License-Identifier: GPL-3.0-or-later
//! Issuing documents: number, data snapshot and PDF in one transaction.

use std::path::{Path, PathBuf};

use orgfin_db::{ledger, numbering};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::common::{audit, check_order, clean, now, open_semester, rule, Res};
use crate::expenses::{self, Expense};
use crate::render::{self, PACK, PACK_VERSION};
use crate::settings::page_setup;
use crate::store::Store;
use crate::text::{in_words, long_date, php, quantity};

/// Someone signing in an absent officer's place, printed as "for the
/// Treasurer". Empty means the officer signs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InCharge {
    pub treasurer: Option<String>,
    pub president: Option<String>,
    pub adviser: Option<String>,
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

    let n = numbering::next_number(&tx, "DV", &sem.ay_code, date)?;
    let data = dv_data(&tx, &x, &n.number, date, &sem.ay_label, in_charge)?;
    let pdf = render::render(&tx, store, "dv", &data)?;
    let replaces: Option<i64> = tx
        .query_row(
            "SELECT o.dv_document_id FROM expense x JOIN expense o ON o.id = x.replaces_expense_id WHERE x.id = ?1",
            [expense_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let attachment = store.attach(&tx, &format!("{}.pdf", n.number), "application/pdf", &pdf)?;
    tx.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, replaces_document_id, data_json,
                               template_pack, template_version, pdf_attachment_id, created_at)
         VALUES ('DV', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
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
    let document_id = tx.last_insert_rowid();
    tx.execute(
        "UPDATE expense SET dv_document_id = ?1 WHERE id = ?2",
        [document_id, expense_id],
    )?;
    audit(
        &tx,
        "issue_dv",
        "expense",
        Some(expense_id),
        None,
        Some(json!({ "document": document_id, "number": n.number, "date": date })),
    )?;
    tx.commit()?;
    Ok(Issued {
        document_id,
        number: n.number,
    })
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
    let (short_code, receipt_days): (String, i64) =
        conn.query_row("SELECT short_code, receipt_due_days FROM org", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let signatory = |role: &str, deputy: &Option<String>| -> Res<Value> {
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT o.full_name, COALESCE(o.printed_title, ?2 || ' ' || k.title)
                   FROM officer o JOIN officer_role k ON k.key = o.role_key
                   JOIN semester s ON s.academic_year_id = o.academic_year_id AND s.status = 'open'
                  WHERE o.role_key = ?1",
                [role, &short_code],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (name, title) = row.unwrap_or_default();
        Ok(match clean(deputy) {
            Some(d) => json!({ "name": d, "title": format!("for the {title}") }),
            None => json!({ "name": name, "title": title }),
        })
    };
    Ok(json!({
        "draft": false,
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
            "prepared": signatory("treasurer", &in_charge.treasurer)?,
            "recommending": signatory("president", &in_charge.president)?,
            "approved": signatory("adviser", &in_charge.adviser)?,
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
    let (number, data, attachment): (String, String, Option<i64>) = conn
        .query_row(
            "SELECT number, data_json, pdf_attachment_id FROM document WHERE id = ?1",
            [document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That document does not exist."))?;
    if let Some(id) = attachment {
        if let Ok((path, bytes)) = store.read(conn, id) {
            return Ok((number, Some(path), bytes));
        }
    }
    let data: Value = serde_json::from_str(&data)?;
    let pdf = render::render(conn, store, "dv", &data)?;
    Ok((number, None, pdf))
}

/// Saves a copy of an issued document's PDF where the treasurer chose.
pub fn export_document(conn: &Connection, store: &Store, document_id: i64, to: &Path) -> Res<()> {
    let (_, _, bytes) = document_pdf(conn, store, document_id)?;
    crate::store::write_new(to, &bytes)
}
