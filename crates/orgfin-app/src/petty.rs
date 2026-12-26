// SPDX-License-Identifier: GPL-3.0-or-later
//! Petty cash: a small budget set by resolution, kept in the Petty Cash box
//! and spent with numbered vouchers instead of a resolution for each purchase.
//!
//! The box and the budget go together. Every peso of the budget is in the box,
//! so cash moves in only with a resolution and out only with a voucher or when
//! it is given back.

use std::collections::BTreeSet;

use orgfin_db::postings;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::cash::Share;
use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, total, Res,
};
use crate::documents::{issue, letterhead, signatory, InCharge, Issued};
use crate::liquidation::named;
use crate::resolutions::{authorizes, check_fund, FundUse};
use crate::store::Store;
use crate::text::{in_words, long_date, php};

const PROJECT: &str = "Petty Cash";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PettyLine {
    pub id: i64,
    pub particulars: String,
    pub reference: Option<String>,
    pub amount: i64,
    pub vendor: Option<String>,
    pub ar_document_id: Option<i64>,
    pub ar_number: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PettyVoucher {
    pub id: i64,
    pub document_id: i64,
    pub number: String,
    pub date: String,
    pub payee: String,
    pub purpose: String,
    pub fund: String,
    pub total: i64,
    pub files: i64,
    pub voided_on: Option<String>,
    pub void_reason: Option<String>,
    pub lines: Vec<PettyLine>,
}

/// Money put in or given back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Funding {
    pub id: i64,
    pub date: String,
    pub resolution: String,
    /// Below zero when it was given back.
    pub amount: i64,
    pub funds: Vec<Share>,
    pub undone: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PettyCash {
    /// No place of this kind is set up when empty.
    pub location: Option<String>,
    pub balance: i64,
    /// What is left of the budget.
    pub budget: i64,
    /// Cash in the box that no resolution covers this semester, from an
    /// earlier semester or an older OrgFin.
    pub loose: i64,
    /// Remind at or below this.
    pub low: Option<i64>,
    pub refill: bool,
    pub funds: Vec<FundUse>,
    pub vouchers: Vec<PettyVoucher>,
    pub fundings: Vec<Funding>,
}

fn project(conn: &Connection, semester: i64) -> Res<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM project WHERE semester_id = ?1 AND kind = 'petty_cash'",
            [semester],
            |r| r.get(0),
        )
        .optional()?)
}

fn location(conn: &Connection) -> Res<Option<(i64, String)>> {
    Ok(conn
        .query_row(
            "SELECT id, name FROM location WHERE kind = 'petty_cash'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// What the box holds at the end of a semester, or now for the open one.
fn balance(conn: &Connection, semester: i64) -> Res<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(j.amount), 0) FROM journal_line j
           JOIN location l ON l.id = j.location_id AND l.kind = 'petty_cash'
           JOIN journal_entry e ON e.id = j.entry_id JOIN semester s ON s.id = e.semester_id
          WHERE s.starts_on <= (SELECT starts_on FROM semester WHERE id = ?1)",
        [semester],
        |r| r.get(0),
    )?)
}

fn funds(conn: &Connection, project: Option<i64>) -> Res<Vec<FundUse>> {
    Ok(conn
        .prepare(
            "SELECT p.fund_id, f.name, p.allocated, p.spent, p.remaining
               FROM project_fund_remaining p JOIN fund f ON f.id = p.fund_id
              WHERE p.project_id = ?1 ORDER BY f.sort_order, f.id",
        )?
        .query_map([project], |r| {
            Ok(FundUse {
                fund_id: r.get(0)?,
                fund: r.get(1)?,
                allocated: r.get(2)?,
                spent: r.get(3)?,
                remaining: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?)
}

/// Cash and budget now, without the lists. The reminder uses it too.
pub(crate) fn state(conn: &Connection) -> Res<PettyCash> {
    let sem = open_semester(conn)?;
    let place = location(conn)?;
    let funds = funds(conn, project(conn, sem.id)?)?;
    let balance = balance(conn, sem.id)?;
    let budget = funds.iter().map(|f| f.remaining).sum::<i64>();
    let low: Option<i64> = conn.query_row("SELECT petty_cash_low FROM org", [], |r| r.get(0))?;
    Ok(PettyCash {
        location: place.map(|p| p.1),
        balance,
        budget,
        loose: (balance - budget).max(0),
        low,
        refill: funds.iter().any(|f| f.allocated > 0) && low.is_some_and(|l| budget <= l),
        funds,
        vouchers: Vec::new(),
        fundings: Vec::new(),
    })
}

/// The petty cash page.
pub fn petty_cash(conn: &Connection) -> Res<PettyCash> {
    let sem = open_semester(conn)?;
    let mut out = state(conn)?;
    let Some(project) = project(conn, sem.id)? else {
        return Ok(out);
    };
    out.vouchers = conn
        .prepare(
            "SELECT v.id, d.id, d.number, v.voucher_date, v.payee_name, v.purpose, f.name,
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE petty_cash_voucher_id = v.id),
                    (SELECT COUNT(*) FROM record_file WHERE petty_cash_voucher_id = v.id AND removed_at IS NULL),
                    d.voided_on, d.void_reason
               FROM petty_cash_voucher v JOIN document d ON d.id = v.document_id JOIN fund f ON f.id = v.fund_id
              WHERE v.project_id = ?1 ORDER BY v.id DESC",
        )?
        .query_map([project], |r| {
            Ok(PettyVoucher {
                id: r.get(0)?,
                document_id: r.get(1)?,
                number: r.get(2)?,
                date: r.get(3)?,
                payee: r.get(4)?,
                purpose: r.get(5)?,
                fund: r.get(6)?,
                total: r.get(7)?,
                files: r.get(8)?,
                voided_on: r.get(9)?,
                void_reason: r.get(10)?,
                lines: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut lines = conn.prepare(
        "SELECT r.id, r.particulars, r.reference, r.amount, r.vendor_name, r.ar_document_id, d.number
           FROM expense_receipt r LEFT JOIN document d ON d.id = r.ar_document_id
          WHERE r.petty_cash_voucher_id = ?1 ORDER BY r.id",
    )?;
    for v in &mut out.vouchers {
        v.lines = lines
            .query_map([v.id], |r| {
                Ok(PettyLine {
                    id: r.get(0)?,
                    particulars: r.get(1)?,
                    reference: r.get(2)?,
                    amount: r.get(3)?,
                    vendor: r.get(4)?,
                    ar_document_id: r.get(5)?,
                    ar_number: r.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
    }
    out.fundings = conn
        .prepare(
            "SELECT a.id, a.entry_date, r.number,
                    EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id)
               FROM allocation_entry a JOIN resolution r ON r.id = a.resolution_id
              WHERE a.semester_id = ?1 AND a.kind = 'petty_cash' ORDER BY a.id DESC",
        )?
        .query_map([sem.id], |r| {
            Ok(Funding {
                id: r.get(0)?,
                date: r.get(1)?,
                resolution: r.get(2)?,
                amount: 0,
                funds: Vec::new(),
                undone: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut shares = conn
        .prepare("SELECT fund_id, amount FROM allocation_line WHERE entry_id = ?1 ORDER BY id")?;
    for f in &mut out.fundings {
        f.funds = shares
            .query_map([f.id], |r| {
                Ok(Share {
                    fund_id: r.get(0)?,
                    amount: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        f.amount = f.funds.iter().map(|s| s.amount).sum();
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundingInput {
    pub resolution_id: i64,
    pub date: String,
    /// The source funds that the resolution names.
    pub funds: Vec<Share>,
    /// Where the cash comes from. Not needed when enough unbudgeted cash is
    /// in the box already.
    pub from_location: Option<i64>,
    pub reference: Option<String>,
}

/// Sets up or refills petty cash: the budget from each fund, and the cash into
/// the box. Cash already there without a budget is used first. Returns what
/// moved.
pub fn fund(conn: &mut Connection, input: &FundingInput) -> Res<i64> {
    let sum = amounts(&input.funds)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let (box_id, _) =
        location(&tx)?.ok_or_else(|| rule("Add Petty Cash as a place for money in Settings."))?;
    let adopted: String = tx
        .query_row(
            "SELECT adopted_on FROM resolution WHERE id = ?1",
            [input.resolution_id],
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
    let loose = state(&tx)?.loose;
    let petty = match project(&tx, sem.id)? {
        Some(id) => id,
        None => {
            tx.execute(
                "INSERT INTO project (semester_id, kind, name, planned, created_at)
                 VALUES (?1, 'petty_cash', ?2, 0, ?3)",
                params![sem.id, PROJECT, now()],
            )?;
            tx.last_insert_rowid()
        }
    };
    for s in &input.funds {
        let (name, restricted) = check_fund(&tx, sem.id, s.fund_id)?;
        if restricted && !authorizes(&tx, input.resolution_id, s.fund_id)? {
            return Err(rule(format!(
                "{name} is restricted, and this resolution is not marked as authorizing its use."
            )));
        }
    }
    let entry = allocate(
        &tx,
        sem.id,
        petty,
        input.resolution_id,
        &input.date,
        &input.funds,
        1,
    )?;
    for f in funds(&tx, Some(petty))? {
        let cash: i64 = tx.query_row(
            "SELECT balance FROM fund_balance WHERE fund_id = ?1",
            [f.fund_id],
            |r| r.get(0),
        )?;
        if f.remaining > cash {
            return Err(rule(format!(
                "{} holds {}, less than the {} it would have in petty cash.",
                f.fund,
                php(cash),
                php(f.remaining)
            )));
        }
    }
    let moved = sum - loose.min(sum);
    let journal = if moved > 0 {
        let from = input
            .from_location
            .filter(|l| *l != box_id)
            .ok_or_else(|| rule("Choose where the cash comes from."))?;
        let reference = clean(&input.reference);
        Some(postings::transfer_cash(
            &tx,
            sem.id,
            from,
            box_id,
            moved,
            &input.date,
            reference.as_deref(),
            &now(),
        )?)
    } else {
        None
    };
    record(&tx, entry, journal)?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "fund_petty_cash",
        "allocation_entry",
        Some(entry),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(moved)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GiveBackInput {
    pub date: String,
    pub funds: Vec<Share>,
    pub to_location: i64,
    pub reference: Option<String>,
}

/// Takes unspent petty cash out of the box and returns its budget to the
/// funds. Cites the resolution that last set the budget.
pub fn give_back(conn: &mut Connection, input: &GiveBackInput) -> Res<i64> {
    let sum = amounts(&input.funds)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let none = || rule("Petty cash is not set up this semester.");
    let petty = project(&tx, sem.id)?.ok_or_else(none)?;
    let (resolution, since): (i64, String) = tx
        .query_row(
            "SELECT a.resolution_id, a.entry_date FROM allocation_entry a
              WHERE a.semester_id = ?1 AND a.kind = 'petty_cash'
                AND (SELECT SUM(amount) FROM allocation_line WHERE entry_id = a.id) > 0
                AND NOT EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id)
              ORDER BY a.id DESC LIMIT 1",
            [sem.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(none)?;
    check_order("The last refill", &since, "The date", &input.date)?;
    let left = funds(&tx, Some(petty))?;
    for s in &input.funds {
        let f = left.iter().find(|f| f.fund_id == s.fund_id);
        let has = f.map_or(0, |f| f.remaining.max(0));
        if s.amount > has {
            return Err(rule(format!(
                "{} has only {} left in petty cash.",
                f.map_or("That fund", |f| f.fund.as_str()),
                php(has)
            )));
        }
    }
    let entry = allocate(
        &tx,
        sem.id,
        petty,
        resolution,
        &input.date,
        &input.funds,
        -1,
    )?;
    let (box_id, _) = location(&tx)?.ok_or_else(none)?;
    let reference = clean(&input.reference);
    let journal = postings::transfer_cash(
        &tx,
        sem.id,
        box_id,
        input.to_location,
        sum,
        &input.date,
        reference.as_deref(),
        &now(),
    )?;
    record(&tx, entry, Some(journal))?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "give_back_petty_cash",
        "allocation_entry",
        Some(entry),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(sum)
}

/// Undoes a mistyped refill or return: the budget and the cash both go back.
pub fn undo_funding(conn: &mut Connection, id: i64, date: &str, reason: &str, by: &str) -> Res<()> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let (resolution, entry_date, undone, journal): (i64, String, bool, Option<i64>) = tx
        .query_row(
            "SELECT a.resolution_id, a.entry_date,
                    EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id), f.journal_entry_id
               FROM allocation_entry a JOIN petty_cash_funding f ON f.allocation_entry_id = a.id
              WHERE a.id = ?1 AND a.semester_id = ?2 AND a.kind = 'petty_cash'",
            [id, sem.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That entry does not exist."))?;
    if undone {
        return Err(rule("That is already undone."));
    }
    check_order("The entry", &entry_date, "The date", date)?;
    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, resolution_id, reverses_id, memo, created_at)
         VALUES (?1, 'reversal', ?2, ?3, ?4, ?5, ?6)",
        params![sem.id, date, resolution, id, reason, now()],
    )?;
    let new = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount)
         SELECT ?1, project_id, fund_id, -amount FROM allocation_line WHERE entry_id = ?2 ORDER BY id",
        [new, id],
    )?;
    for f in funds(&tx, project(&tx, sem.id)?)? {
        if f.remaining < 0 {
            return Err(rule(format!(
                "Vouchers have already used {} of this. Void them first, or give back what is left.",
                php(-f.remaining)
            )));
        }
    }
    let reversal = match journal {
        Some(e) => Some(postings::reverse_entry(&tx, e, date, &reason, &by, &now())?),
        None => None,
    };
    check_backed(&tx)?;
    audit(
        &tx,
        "undo_petty_cash",
        "allocation_entry",
        Some(id),
        None,
        Some(json!({ "date": date, "reason": reason, "recordedBy": by, "reversal": reversal })),
    )?;
    tx.commit()?;
    Ok(())
}

fn amounts(shares: &[Share]) -> Res<i64> {
    if shares.is_empty() {
        return Err(rule("Name at least one fund and its amount."));
    }
    let mut seen = BTreeSet::new();
    for s in shares {
        if s.amount <= 0 {
            return Err(rule("Every amount must be more than zero."));
        }
        if !seen.insert(s.fund_id) {
            return Err(rule("A fund appears twice. Combine its amounts."));
        }
    }
    total(shares.iter().map(|s| s.amount))
}

fn allocate(
    tx: &Transaction,
    semester: i64,
    project: i64,
    resolution: i64,
    date: &str,
    shares: &[Share],
    sign: i64,
) -> Res<i64> {
    parse_date("The date", date)?;
    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, resolution_id, created_at)
         VALUES (?1, 'petty_cash', ?2, ?3, ?4)",
        params![semester, date, resolution, now()],
    )?;
    let entry = tx.last_insert_rowid();
    for s in shares {
        tx.execute(
            "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount) VALUES (?1, ?2, ?3, ?4)",
            params![entry, project, s.fund_id, sign * s.amount],
        )?;
    }
    Ok(entry)
}

fn record(tx: &Transaction, allocation: i64, journal: Option<i64>) -> Res<()> {
    tx.execute(
        "INSERT INTO petty_cash_funding (allocation_entry_id, journal_entry_id) VALUES (?1, ?2)",
        params![allocation, journal],
    )?;
    Ok(())
}

/// Refuses a change that leaves less in the box than its budget.
pub(crate) fn check_backed(tx: &Transaction) -> Res<()> {
    let p = state(tx)?;
    if p.balance < p.budget {
        return Err(rule(format!(
            "Petty Cash would hold {}, less than its budget of {}. Use the Petty Cash page to give cash back.",
            php(p.balance),
            php(p.budget)
        )));
    }
    Ok(())
}

/// When to be reminded of a refill. Empty turns the reminder off.
pub fn set_low(conn: &mut Connection, low: Option<i64>) -> Res<()> {
    if low.is_some_and(|l| l < 0) {
        return Err(rule("The amount can't be negative."));
    }
    let tx = conn.transaction()?;
    let before: Option<i64> = tx.query_row("SELECT petty_cash_low FROM org", [], |r| r.get(0))?;
    tx.execute("UPDATE org SET petty_cash_low = ?1", [low])?;
    audit(
        &tx,
        "petty_cash_reminder",
        "org",
        None,
        Some(json!({ "low": before })),
        Some(json!({ "low": low })),
    )?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoucherLine {
    pub particulars: String,
    /// The official receipt's number, when it is known already.
    pub reference: Option<String>,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoucherInput {
    pub date: String,
    pub purpose: String,
    pub payee: String,
    pub fund_id: i64,
    pub lines: Vec<VoucherLine>,
}

/// Spends petty cash: takes the next number, prints the voucher, and takes the
/// amount out of the box and out of the fund. Never above what is left of the
/// budget.
pub fn issue_voucher(
    conn: &mut Connection,
    store: &Store,
    input: &VoucherInput,
    in_charge: &InCharge,
) -> Res<Issued> {
    parse_date("The date", &input.date)?;
    let purpose = required("The purpose", &input.purpose)?;
    let payee = required("Who receives the cash", &input.payee)?;
    if input.lines.is_empty() {
        return Err(rule("Add at least one line."));
    }
    for l in &input.lines {
        required("What it is for", &l.particulars)?;
        if l.amount <= 0 {
            return Err(rule("Every amount must be more than zero."));
        }
    }
    let sum = total(input.lines.iter().map(|l| l.amount))?;

    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let petty = project(&tx, sem.id)?
        .ok_or_else(|| rule("Petty cash is not set up this semester. A resolution does that."))?;
    let left = funds(&tx, Some(petty))?;
    let fund = left
        .iter()
        .find(|f| f.fund_id == input.fund_id)
        .ok_or_else(|| rule("Choose a fund that has petty cash."))?;
    if sum > fund.remaining {
        return Err(rule(format!(
            "{} has {} left in petty cash, short by {}. Refill it first, or use a DV.",
            fund.fund,
            php(fund.remaining.max(0)),
            php(sum - fund.remaining.max(0))
        )));
    }
    let first: String = tx.query_row(
        "SELECT MIN(a.entry_date) FROM allocation_entry a JOIN allocation_line l ON l.entry_id = a.id
          WHERE a.kind = 'petty_cash' AND l.project_id = ?1 AND l.fund_id = ?2 AND l.amount > 0
            AND NOT EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id)",
        [petty, input.fund_id],
        |r| r.get(0),
    )?;
    check_order(
        "The day petty cash was set up",
        &first,
        "The voucher's date",
        &input.date,
    )?;
    named(
        &tx,
        "treasurer",
        &in_charge.treasurer,
        "prepares the voucher",
    )?;
    named(
        &tx,
        "president",
        &in_charge.president,
        "approves the voucher",
    )?;

    tx.execute(
        "INSERT INTO petty_cash_voucher (project_id, fund_id, voucher_date, purpose, payee_name, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![petty, input.fund_id, input.date, purpose, payee, now()],
    )?;
    let id = tx.last_insert_rowid();
    for l in &input.lines {
        tx.execute(
            "INSERT INTO expense_receipt (petty_cash_voucher_id, receipt_date, reference, particulars, amount, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, input.date, clean(&l.reference), l.particulars.trim(), l.amount, now()],
        )?;
    }
    let pcv = issue(&tx, store, "PCV", &sem, &input.date, None, |number| {
        let lines: Vec<_> = input
            .lines
            .iter()
            .map(|l| {
                json!({
                    "particulars": l.particulars.trim(),
                    "reference": clean(&l.reference),
                    "amount": php(l.amount),
                })
            })
            .collect();
        Ok(json!({
            "voucherId": id,
            "number": number,
            "date": long_date(&input.date),
            "payee": payee,
            "purpose": purpose,
            "fund": fund.fund,
            "lines": lines,
            "total": php(sum),
            "words": in_words(sum),
            "signatories": {
                "prepared": signatory(&tx, "treasurer", &in_charge.treasurer)?,
                "approved": signatory(&tx, "president", &in_charge.president)?,
                "received": { "name": payee, "title": "Signature over printed name" },
            },
            "letterhead": letterhead(&tx)?,
        }))
    })?;
    tx.execute(
        "UPDATE petty_cash_voucher SET document_id = ?1 WHERE id = ?2",
        [pcv.document_id, id],
    )?;
    let entry = postings::spend_petty_cash(&tx, id, &now())?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "issue_pcv",
        "petty_cash_voucher",
        Some(id),
        None,
        Some(json!({ "number": pcv.number, "entry": entry, "voucher": after })),
    )?;
    tx.commit()?;
    Ok(pcv)
}

/// Voids a voucher. The cash goes back into the box and its budget is free
/// again; the number stays used.
pub fn void_voucher(conn: &mut Connection, id: i64, date: &str, reason: &str, by: &str) -> Res<()> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let (issued, status, document, entry): (String, String, i64, i64) = tx
        .query_row(
            "SELECT v.voucher_date, d.status, d.id, v.entry_id
               FROM petty_cash_voucher v JOIN document d ON d.id = v.document_id
               JOIN project p ON p.id = v.project_id
              WHERE v.id = ?1 AND p.semester_id = ?2",
            [id, sem.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That petty cash voucher does not exist."))?;
    if status == "void" {
        return Err(rule("This voucher is already void."));
    }
    check_order("The voucher's date", &issued, "The date", date)?;
    let signed: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM expense_receipt WHERE petty_cash_voucher_id = ?1 AND ar_document_id IS NOT NULL)",
        [id],
        |r| r.get(0),
    )?;
    if signed {
        return Err(rule(
            "A vendor signed an Acknowledgement Receipt for this voucher. Void that first.",
        ));
    }
    let reversal = postings::reverse_entry(&tx, entry, date, &reason, &by, &now())?;
    tx.execute(
        "UPDATE document SET status = 'void', voided_on = ?1, void_reason = ?2 WHERE id = ?3",
        params![date, reason, document],
    )?;
    audit(
        &tx,
        "void_pcv",
        "petty_cash_voucher",
        Some(id),
        None,
        Some(json!({ "date": date, "reason": reason, "recordedBy": by, "reversal": reversal })),
    )?;
    tx.commit()?;
    Ok(())
}
