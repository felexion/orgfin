// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening balances, income, moving cash, and the journal.

use std::collections::BTreeSet;

use orgfin_db::postings::{self, Opening};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, total, Res,
};
use crate::notes::check_no_note_after;
use crate::petty;
use crate::resolutions::{authorizes, check_fund};
use crate::text::php;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningLine {
    pub fund_id: i64,
    pub location_id: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningInput {
    pub date: String,
    pub lines: Vec<OpeningLine>,
}

pub fn opening_balances(conn: &mut Connection, input: &OpeningInput) -> Res<i64> {
    parse_date("The date", &input.date)?;
    total(input.lines.iter().map(|l| l.amount))?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let lines: Vec<Opening> = input
        .lines
        .iter()
        .map(|l| Opening {
            fund_id: l.fund_id,
            location_id: l.location_id,
            amount: l.amount,
        })
        .collect();
    let id = postings::opening_balance(&tx, sem.id, &input.date, &lines, &now())?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "opening_balances",
        "journal_entry",
        Some(id),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    pub fund_id: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomeInput {
    pub category_id: i64,
    pub location_id: i64,
    pub amount: i64,
    pub date: String,
    pub reference: String,
    pub shares: Vec<Share>,
    /// The booklet receipt given for it, and who paid.
    pub receipt_no: Option<String>,
    pub payer: Option<String>,
}

/// Income with the fund split typed by the treasurer.
pub fn record_income(conn: &mut Connection, input: &IncomeInput) -> Res<i64> {
    parse_date("The date", &input.date)?;
    let receipt = match clean(&input.receipt_no) {
        Some(no) => Some((
            no,
            required(
                "Who paid, as written on the receipt,",
                input.payer.as_deref().unwrap_or_default(),
            )?,
        )),
        None => None,
    };
    // The receipt is reference enough.
    let reference = match &receipt {
        Some((no, _)) if input.reference.trim().is_empty() => no.clone(),
        _ => required(
            "A reference (receipt number, AR or other)",
            &input.reference,
        )?,
    };
    let split = total(input.shares.iter().map(|s| s.amount))?;
    if split != input.amount {
        return Err(rule(format!(
            "The fund split adds up to {}, not {}.",
            php(split),
            php(input.amount)
        )));
    }
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let shares: Vec<(i64, i64)> = input.shares.iter().map(|s| (s.fund_id, s.amount)).collect();
    let id = postings::record_manual_income(
        &tx,
        sem.id,
        input.category_id,
        input.location_id,
        input.amount,
        &shares,
        &input.date,
        Some(&reference),
        &now(),
    )?;
    if let Some((no, payer)) = &receipt {
        tx.execute(
            "INSERT INTO collection_receipt (semester_id, receipt_no, receipt_date, payer_name, entry_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![sem.id, no, input.date, payer, id, now()],
        )?;
    }
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "record_income",
        "journal_entry",
        Some(id),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferInput {
    pub from_location: i64,
    pub to_location: i64,
    pub amount: i64,
    pub date: String,
    pub reference: Option<String>,
}

/// A deposit or a withdrawal. Cash goes into Petty Cash only with a
/// resolution, on its own page, and what its budget covers stays there.
pub fn transfer(conn: &mut Connection, input: &TransferInput) -> Res<i64> {
    parse_date("The date", &input.date)?;
    let reference = clean(&input.reference);
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let into_petty: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM location WHERE id = ?1 AND kind = 'petty_cash')",
        [input.to_location],
        |r| r.get(0),
    )?;
    if into_petty {
        return Err(rule(
            "Petty cash is set up and refilled by a resolution. Use the Petty Cash page.",
        ));
    }
    let id = postings::transfer_cash(
        &tx,
        sem.id,
        input.from_location,
        input.to_location,
        input.amount,
        &input.date,
        reference.as_deref(),
        &now(),
    )?;
    petty::check_backed(&tx)?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "transfer",
        "journal_entry",
        Some(id),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundTransferInput {
    pub resolution_id: i64,
    pub date: String,
    /// What each fund gives and what each fund gets, as the resolution states
    /// it. All amounts are positive, and both add up to the same.
    pub from: Vec<Share>,
    pub to: Vec<Share>,
}

/// Moves money from some funds to others by resolution. The cash stays where it
/// is. Returns warnings: funds left with less than their budgets. The body
/// adopted it, so that only warns, as with a budget. With `commit` false every
/// check runs and nothing is saved.
pub fn transfer_funds(
    conn: &mut Connection,
    input: &FundTransferInput,
    commit: bool,
) -> Res<Vec<String>> {
    parse_date("The date", &input.date)?;
    if input.from.is_empty() || input.to.is_empty() {
        return Err(rule(
            "Choose at least one fund to take from and one to give to.",
        ));
    }
    let mut seen = BTreeSet::new();
    for s in input.from.iter().chain(&input.to) {
        if s.amount <= 0 {
            return Err(rule("Every amount must be more than zero."));
        }
        if !seen.insert(s.fund_id) {
            return Err(rule("Each fund can be chosen only once."));
        }
    }
    let given = total(input.from.iter().map(|s| s.amount))?;
    let got = total(input.to.iter().map(|s| s.amount))?;
    if given != got {
        return Err(rule(format!(
            "The funds give {} but get {}. Both must be the same.",
            php(given),
            php(got)
        )));
    }
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let adopted: String = tx
        .query_row(
            "SELECT adopted_on FROM resolution WHERE id = ?1 AND academic_year_id = ?2",
            [input.resolution_id, sem.ay_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule("Choose the resolution."))?;
    check_order(
        "The resolution's adoption",
        &adopted,
        "The date",
        &input.date,
    )?;
    for s in &input.to {
        check_fund(&tx, sem.id, s.fund_id)?;
    }
    for s in &input.from {
        let (fund, restricted) = check_fund(&tx, sem.id, s.fund_id)?;
        if restricted && !authorizes(&tx, input.resolution_id, s.fund_id)? {
            return Err(rule(format!(
                "{fund} is restricted, and this resolution is not marked as authorizing its use."
            )));
        }
    }
    let moves: Vec<(i64, i64)> = input
        .from
        .iter()
        .map(|s| (s.fund_id, -s.amount))
        .chain(input.to.iter().map(|s| (s.fund_id, s.amount)))
        .collect();
    let id = postings::fund_transfer(
        &tx,
        sem.id,
        input.resolution_id,
        &input.date,
        &moves,
        &now(),
    )?;
    let mut warnings = Vec::new();
    for s in &input.from {
        let (name, cash, unallocated): (String, i64, i64) = tx.query_row(
            "SELECT name, cash, unallocated FROM fund_allocation WHERE fund_id = ?1",
            [s.fund_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if unallocated < 0 {
            warnings.push(format!(
                "{name} would hold {} but has {} budgeted for projects, {} more than its cash.",
                php(cash),
                php(cash - unallocated),
                php(-unallocated)
            ));
        }
    }
    if commit {
        let after = serde_json::to_value(input)?;
        audit(
            &tx,
            "transfer_funds",
            "journal_entry",
            Some(id),
            None,
            Some(after),
        )?;
        tx.commit()?;
    }
    Ok(warnings)
}

/// Undoes an opening balance, an income entry, a cash transfer, a transfer
/// between funds, or bank interest and charges. An expense's entries are undone by cancelling the expense, which also voids
/// its DV.
pub fn reverse(
    conn: &mut Connection,
    entry_id: i64,
    date: &str,
    reason: &str,
    by: &str,
) -> Res<i64> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let (kind, expense, entry_date): (String, Option<i64>, String) = tx
        .query_row(
            "SELECT kind, expense_id, entry_date FROM journal_entry WHERE id = ?1",
            [entry_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That entry does not exist."))?;
    if expense.is_some() {
        return Err(rule(
            "This entry belongs to an expense. Cancel the expense instead.",
        ));
    }
    if ![
        "opening_balance",
        "income",
        "location_transfer",
        "fund_transfer",
        "bank_adjustment",
    ]
    .contains(&kind.as_str())
    {
        return Err(rule("This kind of entry can't be undone here."));
    }
    let funded: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM petty_cash_funding WHERE journal_entry_id = ?1)",
        [entry_id],
        |r| r.get(0),
    )?;
    if funded {
        return Err(rule(
            "This moved petty cash and its budget. Undo it on the Petty Cash page.",
        ));
    }
    check_order("The entry", &entry_date, "The date", date)?;
    check_no_note_after(&tx, entry_id)?;
    let id = postings::reverse_entry(&tx, entry_id, date, &reason, &by, &now())?;
    petty::check_backed(&tx)?;
    audit(
        &tx,
        "reverse",
        "journal_entry",
        Some(entry_id),
        None,
        Some(json!({ "reversal": id, "reason": reason, "recordedBy": by })),
    )?;
    tx.commit()?;
    Ok(id)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalLine {
    pub fund: Option<String>,
    pub location: Option<String>,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub id: i64,
    pub kind: String,
    pub date: String,
    pub reference: Option<String>,
    pub category: Option<String>,
    pub expense_id: Option<i64>,
    pub project: Option<String>,
    pub dv_number: Option<String>,
    pub pcv_number: Option<String>,
    /// `interest`, `tax` or `charge`.
    pub bank_type: Option<String>,
    /// The number of the resolution behind a transfer between funds.
    pub resolution: Option<String>,
    pub reason: Option<String>,
    pub recorded_by: Option<String>,
    pub reverses: Option<i64>,
    pub reversed_by: Option<i64>,
    /// Can be undone from the journal screen.
    pub reversible: bool,
    pub lines: Vec<JournalLine>,
}

/// Every entry of the open semester, newest first.
pub fn journal(conn: &Connection) -> Res<Vec<JournalEntry>> {
    let sem = open_semester(conn)?;
    let mut rows: Vec<JournalEntry> = conn
        .prepare(
            "SELECT e.id, e.kind, e.entry_date, e.reference, c.name, e.expense_id, p.name, d.number,
                    a.reason, a.recorded_by, a.reverses_entry_id, a.reversed_by_entry_id,
                    e.kind IN ('opening_balance', 'income', 'location_transfer', 'fund_transfer', 'bank_adjustment')
                        AND e.expense_id IS NULL AND a.reversed_by_entry_id IS NULL
                        AND NOT EXISTS (SELECT 1 FROM petty_cash_funding f WHERE f.journal_entry_id = e.id),
                    v.number, b.type, t.number
               FROM journal_entry e
               LEFT JOIN bank_adjustment b ON b.entry_id = e.id
               JOIN journal_entry_audit a ON a.entry_id = e.id
               LEFT JOIN income_category c ON c.id = e.income_category_id
               LEFT JOIN expense x ON x.id = e.expense_id
               LEFT JOIN project p ON p.id = x.project_id
               LEFT JOIN document d ON d.id = x.dv_document_id
               LEFT JOIN document v ON v.id = e.document_id AND v.doc_type = 'PCV'
               LEFT JOIN journal_entry ft ON ft.id = COALESCE(e.reverses_entry_id, e.id) AND ft.kind = 'fund_transfer'
               LEFT JOIN resolution t ON t.id = ft.resolution_id
              WHERE e.semester_id = ?1 ORDER BY e.entry_date DESC, e.id DESC",
        )?
        .query_map([sem.id], |r| {
            Ok(JournalEntry {
                id: r.get(0)?,
                kind: r.get(1)?,
                date: r.get(2)?,
                reference: r.get(3)?,
                category: r.get(4)?,
                expense_id: r.get(5)?,
                project: r.get(6)?,
                dv_number: r.get(7)?,
                reason: r.get(8)?,
                recorded_by: r.get(9)?,
                reverses: r.get(10)?,
                reversed_by: r.get(11)?,
                reversible: r.get(12)?,
                pcv_number: r.get(13)?,
                bank_type: r.get(14)?,
                resolution: r.get(15)?,
                lines: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare(
        "SELECT f.name, l.name, j.amount FROM journal_line j LEFT JOIN fund f ON f.id = j.fund_id
           LEFT JOIN location l ON l.id = j.location_id WHERE j.entry_id = ?1 ORDER BY j.id",
    )?;
    for e in &mut rows {
        e.lines = stmt
            .query_map([e.id], |r| {
                Ok(JournalLine {
                    fund: r.get(0)?,
                    location: r.get(1)?,
                    amount: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
    }
    Ok(rows)
}
