// SPDX-License-Identifier: GPL-3.0-or-later
//! The money API the app calls.
//!
//! Each function takes an intent ("this member paid 400.00 toward this
//! enrollment", "release this expense") and builds the journal entry itself:
//! which funds, which locations, how much each. None of them accepts journal
//! lines from the caller, so a frontend bug cannot route T-shirt money into
//! the Student Activities Fund or apply the wrong fee ratio. The lines come
//! from [`crate::derive`] and [`crate::ledger::post_entry`] derives them a
//! second time before writing.
//!
//! Every function works inside the caller's transaction and writes nothing
//! that survives an error once the caller drops it.

use rusqlite::{params, OptionalExtension, Transaction};

use crate::derive::{self, Derived};
use crate::ledger::{post_entry, EntryKind, LedgerError, NewEntry, NewLine, NewPayment};
use crate::rules;

type R<T> = Result<T, LedgerError>;

fn rule(msg: impl Into<String>) -> LedgerError {
    LedgerError::Rule(msg.into())
}

fn push(entry: &mut NewEntry, lines: Vec<Derived>, payment: Option<usize>) {
    entry.lines.extend(lines.into_iter().map(|d| NewLine {
        fund_id: d.fund_id,
        location_id: d.location_id,
        amount: d.amount,
        payment,
        fee_part_id: d.fee_part_id,
    }));
}

fn expense_semester(tx: &Transaction, expense_id: i64) -> R<i64> {
    tx.query_row(
        "SELECT semester_id FROM expense_status WHERE expense_id = ?1",
        [expense_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| rule(format!("expense {expense_id} does not exist")))
}

/// One opening balance: what a fund holds in a location on the day OrgFin
/// starts keeping the books.
#[derive(Debug, Clone, Copy)]
pub struct Opening {
    pub fund_id: i64,
    pub location_id: i64,
    pub amount: i64,
}

/// Records the balances carried in from paper books. Allowed only before any
/// other entry in the semester.
pub fn opening_balance(
    tx: &Transaction,
    semester_id: i64,
    date: &str,
    balances: &[Opening],
    now: &str,
) -> R<i64> {
    let mut e = NewEntry::new(semester_id, EntryKind::OpeningBalance, date);
    for b in balances {
        if b.amount <= 0 {
            return Err(rule("an opening balance must be more than zero"));
        }
        e.lines.push(NewLine {
            fund_id: Some(b.fund_id),
            location_id: Some(b.location_id),
            amount: b.amount,
            ..Default::default()
        });
    }
    post_entry(tx, &e, now)
}

/// What one booklet receipt pays for.
#[derive(Debug, Clone, Copy)]
pub enum Pay {
    /// Part or all of what is owed on an enrollment; split pro rata.
    Enrollment { enrollment_id: i64, amount: i64 },
    /// A promissory note, paid in full.
    Note(i64),
    /// A fine, paid in full.
    Fine(i64),
}

/// A collection written on a pre-printed booklet receipt. The cash lands in
/// Cash on Hand.
#[derive(Debug, Clone)]
pub struct Collection<'a> {
    pub semester_id: i64,
    pub date: &'a str,
    pub receipt_no: &'a str,
    pub payer_member_id: Option<i64>,
    pub payer_name: &'a str,
    pub received_by: Option<&'a str>,
    pub session_id: Option<i64>,
    /// Statement of Cash Flows row; optional for collections.
    pub category_id: Option<i64>,
    pub items: Vec<Pay>,
}

/// Records a collection and its booklet receipt. Returns the entry id.
pub fn record_collection(tx: &Transaction, c: &Collection, now: &str) -> R<i64> {
    collect(tx, c, None, now)
}

/// `replaces`: (reversed entry, its receipt record) when correcting.
fn collect(tx: &Transaction, c: &Collection, replaces: Option<(i64, i64)>, now: &str) -> R<i64> {
    if c.items.is_empty() {
        return Err(rule("a receipt pays for at least one thing"));
    }
    let mut e = NewEntry::new(c.semester_id, EntryKind::Income, c.date);
    e.reference = Some(c.receipt_no.to_owned());
    e.income_category_id = c.category_id;
    e.replaces_entry_id = replaces.map(|r| r.0);
    for (i, item) in c.items.iter().enumerate() {
        let (payment, lines) = match *item {
            Pay::Enrollment {
                enrollment_id,
                amount,
            } => (
                NewPayment {
                    amount,
                    enrollment_id: Some(enrollment_id),
                    ..Default::default()
                },
                derive::enrollment_lines(tx, enrollment_id, amount, c.semester_id)?,
            ),
            Pay::Note(note) => {
                let (amount, lines) = derive::note_lines(tx, note, c.date, c.semester_id)?;
                (
                    NewPayment {
                        amount,
                        promissory_note_id: Some(note),
                        ..Default::default()
                    },
                    lines,
                )
            }
            Pay::Fine(fine) => {
                let (amount, lines) = derive::fine_lines(tx, fine, c.semester_id)?;
                (
                    NewPayment {
                        amount,
                        fine_id: Some(fine),
                        ..Default::default()
                    },
                    lines,
                )
            }
        };
        e.payments.push(payment);
        push(&mut e, lines, Some(i));
    }
    let entry = post_entry(tx, &e, now)?;
    tx.execute(
        "INSERT INTO collection_receipt (semester_id, receipt_no, receipt_date, payer_member_id, payer_name,
                                         received_by, session_id, entry_id, created_at, replaces_receipt_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            c.semester_id,
            c.receipt_no,
            c.date,
            c.payer_member_id,
            c.payer_name,
            c.received_by,
            c.session_id,
            entry,
            now,
            replaces.map(|r| r.1)
        ],
    )?;
    Ok(entry)
}

/// Income that is not tied to a member's debt (IGP, rentals, monetization),
/// split across funds by the category's rule.
#[allow(clippy::too_many_arguments)]
pub fn record_other_income(
    tx: &Transaction,
    semester_id: i64,
    category_id: i64,
    location_id: i64,
    amount: i64,
    date: &str,
    reference: Option<&str>,
    now: &str,
) -> R<i64> {
    let mut e = NewEntry::new(semester_id, EntryKind::Income, date);
    e.income_category_id = Some(category_id);
    e.reference = reference.map(str::to_owned);
    let lines = derive::category_lines(tx, category_id, amount, location_id, semester_id)?;
    push(&mut e, lines, None);
    post_entry(tx, &e, now)
}

/// Income whose fund split the treasurer types, for categories of kind
/// `manual`. A stopgap until Enrollment Mode derives the split. `shares` lists
/// (fund, amount) and must add up to `amount`.
#[allow(clippy::too_many_arguments)]
pub fn record_manual_income(
    tx: &Transaction,
    semester_id: i64,
    category_id: i64,
    location_id: i64,
    amount: i64,
    shares: &[(i64, i64)],
    date: &str,
    reference: Option<&str>,
    now: &str,
) -> R<i64> {
    let kind: Option<String> = tx
        .query_row(
            "SELECT kind FROM income_category WHERE id = ?1",
            [category_id],
            |r| r.get(0),
        )
        .optional()?;
    if kind.as_deref() != Some("manual") {
        return Err(rule(
            "this income category does not take a typed fund split",
        ));
    }
    let total: i64 = shares.iter().map(|s| s.1).sum();
    if total != amount {
        return Err(rule(format!(
            "the fund split totals {total} but the income is {amount}"
        )));
    }
    let mut e = NewEntry::new(semester_id, EntryKind::Income, date);
    e.income_category_id = Some(category_id);
    e.reference = reference.map(str::to_owned);
    e.lines.extend(shares.iter().map(|&(fund, amount)| NewLine {
        fund_id: Some(fund),
        location_id: Some(location_id),
        amount,
        ..Default::default()
    }));
    post_entry(tx, &e, now)
}

/// Moves cash between locations (deposit, withdrawal for petty cash, ...).
/// Fund balances do not change.
#[allow(clippy::too_many_arguments)]
pub fn transfer_cash(
    tx: &Transaction,
    semester_id: i64,
    from_location: i64,
    to_location: i64,
    amount: i64,
    date: &str,
    reference: Option<&str>,
    now: &str,
) -> R<i64> {
    if amount <= 0 {
        return Err(rule("a transfer must be more than zero"));
    }
    if from_location == to_location {
        return Err(rule("a transfer needs two different locations"));
    }
    let mut e = NewEntry::new(semester_id, EntryKind::LocationTransfer, date);
    e.reference = reference.map(str::to_owned);
    push(
        &mut e,
        vec![
            Derived {
                fund_id: None,
                location_id: Some(from_location),
                fee_part_id: None,
                amount: -amount,
            },
            Derived {
                fund_id: None,
                location_id: Some(to_location),
                fee_part_id: None,
                amount,
            },
        ],
        None,
    );
    post_entry(tx, &e, now)
}

/// Withdraws a signed DV's total from the bank into Cash on Hand and records
/// the withdrawal slip on the expense.
pub fn withdraw_for_expense(
    tx: &Transaction,
    expense_id: i64,
    bank_id: i64,
    date: &str,
    slip_no: Option<&str>,
    now: &str,
) -> R<i64> {
    let mut e = NewEntry::new(
        expense_semester(tx, expense_id)?,
        EntryKind::LocationTransfer,
        date,
    );
    e.expense_id = Some(expense_id);
    e.reference = slip_no.map(str::to_owned);
    push(
        &mut e,
        derive::withdrawal_lines(tx, expense_id, bank_id)?,
        None,
    );
    let entry = post_entry(tx, &e, now)?;
    tx.execute(
        "UPDATE expense SET withdrawal_slip_no = ?1, withdrawn_on = ?2 WHERE id = ?3",
        params![slip_no, date, expense_id],
    )?;
    Ok(entry)
}

/// Hands the cash to the proponent: each fund is charged exactly the share
/// the resolution states, from Cash on Hand. A reimbursement pays receipts
/// that are already in, to the centavo, so they are complete at once.
pub fn release_expense(tx: &Transaction, expense_id: i64, date: &str, now: &str) -> R<i64> {
    let (resolution, lines) = derive::release_lines(tx, expense_id)?;
    let reimburses: bool = tx.query_row(
        "SELECT kind = 'reimbursement' FROM expense WHERE id = ?1",
        [expense_id],
        |r| r.get(0),
    )?;
    if reimburses {
        let receipts: i64 = tx.query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_id = ?1",
            [expense_id],
            |r| r.get(0),
        )?;
        let total: i64 = -lines.iter().map(|l| l.amount).sum::<i64>();
        if receipts != total {
            return Err(rule(format!(
                "a reimbursement pays its receipts exactly: receipts {receipts}, DV {total}"
            )));
        }
    }
    let mut e = NewEntry::new(
        expense_semester(tx, expense_id)?,
        EntryKind::Disbursement,
        date,
    );
    e.expense_id = Some(expense_id);
    e.resolution_id = Some(resolution);
    push(&mut e, lines, None);
    let entry = post_entry(tx, &e, now)?;
    tx.execute(
        "UPDATE expense SET released_on = ?1, receipts_complete_on = CASE WHEN ?3 THEN ?1 END
          WHERE id = ?2",
        params![date, expense_id, reimburses],
    )?;
    Ok(entry)
}

/// Marks the receipts complete and takes back the unspent cash, split back to
/// each fund in proportion to its share. Returns the cash return entry, or
/// `None` when everything was spent. What was released includes additional
/// payments. Spending more than that needs a new resolution and is refused
/// here.
pub fn complete_receipts(
    tx: &Transaction,
    expense_id: i64,
    date: &str,
    now: &str,
) -> R<Option<i64>> {
    let (released, receipts): (i64, i64) = tx.query_row(
        "SELECT (SELECT -COALESCE(SUM(l.amount), 0) FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
                   JOIN expense x ON x.id = e.expense_id
                  WHERE (x.id = ?1 OR x.parent_expense_id = ?1) AND l.fund_id IS NOT NULL),
                (SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_id = ?1)",
        [expense_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let entry = if receipts == released {
        None
    } else {
        let mut e = NewEntry::new(
            expense_semester(tx, expense_id)?,
            EntryKind::CashReturn,
            date,
        );
        e.expense_id = Some(expense_id);
        e.resolution_id = tx.query_row(
            "SELECT resolution_id FROM expense WHERE id = ?1",
            [expense_id],
            |r| r.get(0),
        )?;
        push(&mut e, derive::cash_return_lines(tx, expense_id)?, None);
        Some(post_entry(tx, &e, now)?)
    };
    tx.execute(
        "UPDATE expense SET receipts_complete_on = ?1 WHERE id = ?2",
        params![date, expense_id],
    )?;
    Ok(entry)
}

/// Cancels an expense whose cash went out by mistake (wrong payee, wrong
/// amount on the DV): reverses its release and any cash return, voids its DV
/// (the number stays used) and marks the expense cancelled. The withdrawn
/// cash stays in Cash on Hand until deposited or released again. Refused once
/// receipts are recorded: money actually spent is liquidated, not cancelled.
/// A reimbursement has its receipts from the start, so it can be cancelled.
/// Returns the reversal entries. Redo the DV with [`replace_expense`].
pub fn cancel_expense(
    tx: &Transaction,
    expense_id: i64,
    date: &str,
    reason: &str,
    recorded_by: &str,
    now: &str,
) -> R<Vec<i64>> {
    tx.execute_batch("SAVEPOINT cancel_expense")?;
    let result = cancel_expense_inner(tx, expense_id, date, reason, recorded_by, now);
    match result {
        Ok(v) => {
            tx.execute_batch("RELEASE cancel_expense")?;
            Ok(v)
        }
        Err(e) => {
            tx.execute_batch("ROLLBACK TO cancel_expense; RELEASE cancel_expense")?;
            Err(e)
        }
    }
}

fn cancel_expense_inner(
    tx: &Transaction,
    expense_id: i64,
    date: &str,
    reason: &str,
    recorded_by: &str,
    now: &str,
) -> R<Vec<i64>> {
    let (cancelled, dv, rer, receipts): (bool, Option<i64>, Option<i64>, i64) = tx
        .query_row(
            "SELECT cancelled_on IS NOT NULL, dv_document_id, rer_document_id,
                    (SELECT COUNT(*) FROM expense_receipt WHERE expense_id = x.id AND x.kind <> 'reimbursement')
               FROM expense x WHERE id = ?1",
            [expense_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| rule(format!("expense {expense_id} does not exist")))?;
    if cancelled {
        return Err(rule("the expense is already cancelled"));
    }
    if receipts > 0 {
        return Err(rule(
            "receipts are recorded for this expense; liquidate it instead of cancelling",
        ));
    }
    let entries: Vec<i64> = {
        let mut stmt = tx.prepare(
            "SELECT e.id FROM journal_entry e
              WHERE e.expense_id = ?1 AND e.kind IN ('disbursement', 'cash_return')
                AND NOT EXISTS (SELECT 1 FROM journal_entry r WHERE r.reverses_entry_id = e.id)
              ORDER BY e.id DESC",
        )?;
        let rows = stmt.query_map([expense_id], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut reversals = Vec::with_capacity(entries.len());
    for entry in entries {
        reversals.push(reverse_entry(tx, entry, date, reason, recorded_by, now)?);
    }
    for paper in [dv, rer].into_iter().flatten() {
        tx.execute(
            "UPDATE document SET status = 'void', voided_on = ?1, void_reason = ?2
              WHERE id = ?3 AND status = 'issued'",
            params![date, reason, paper],
        )?;
    }
    tx.execute(
        "UPDATE expense SET cancelled_on = ?1 WHERE id = ?2",
        params![date, expense_id],
    )?;
    Ok(reversals)
}

/// Redoes a cancelled expense: a new expense under the same resolution and
/// project, with the same DV lines and fund shares, linked to the one it
/// replaces. It starts unissued; correct its lines before the new DV is
/// issued, and the release rules apply as for any expense. A reimbursement
/// keeps its receipts.
pub fn replace_expense(tx: &Transaction, cancelled_expense: i64, now: &str) -> R<i64> {
    tx.execute(
        "INSERT INTO expense (project_id, kind, parent_expense_id, resolution_id, payee_name, payee_position,
                              purpose, activity_starts_on, activity_ends_on, other_proponents,
                              replaces_expense_id, created_at)
         SELECT project_id, kind, parent_expense_id, resolution_id, payee_name, payee_position,
                purpose, activity_starts_on, activity_ends_on, other_proponents, id, ?2
           FROM expense WHERE id = ?1",
        params![cancelled_expense, now],
    )?;
    if tx.changes() == 0 {
        return Err(rule(format!("expense {cancelled_expense} does not exist")));
    }
    let new = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO expense_line (expense_id, line_no, particulars, quantity_milli, unit_cost, amount, is_contingency)
         SELECT ?1, line_no, particulars, quantity_milli, unit_cost, amount, is_contingency
           FROM expense_line WHERE expense_id = ?2",
        params![new, cancelled_expense],
    )?;
    tx.execute(
        "INSERT INTO expense_fund_share (expense_id, fund_id, amount)
         SELECT ?1, fund_id, amount FROM expense_fund_share WHERE expense_id = ?2",
        params![new, cancelled_expense],
    )?;
    tx.execute(
        "INSERT INTO expense_receipt (expense_id, receipt_date, reference, particulars, quantity_milli, unit_cost,
                                      amount, attachment_id, vendor_name, ar_document_id, slip, own_money,
                                      expense_line_id, created_at)
         SELECT ?1, r.receipt_date, r.reference, r.particulars, r.quantity_milli, r.unit_cost, r.amount,
                r.attachment_id, r.vendor_name, r.ar_document_id, r.slip, r.own_money,
                -- The same line of the new budget.
                (SELECT n.id FROM expense_line n JOIN expense_line o ON o.line_no = n.line_no
                  WHERE n.expense_id = ?1 AND o.id = r.expense_line_id), ?3
           FROM expense_receipt r WHERE r.expense_id = ?2 ORDER BY r.id",
        params![new, cancelled_expense, now],
    )?;
    Ok(new)
}

/// Pays a petty cash voucher whose document is issued. Petty Cash and the
/// voucher's fund go down by its lines' total, never above the budget.
pub fn spend_petty_cash(tx: &Transaction, voucher_id: i64, now: &str) -> R<i64> {
    let (semester, date, document): (i64, String, Option<i64>) = tx
        .query_row(
            "SELECT p.semester_id, v.voucher_date, v.document_id
               FROM petty_cash_voucher v JOIN project p ON p.id = v.project_id WHERE v.id = ?1",
            [voucher_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| rule(format!("petty cash voucher {voucher_id} does not exist")))?;
    let document = document.ok_or_else(|| rule("the petty cash voucher is not issued"))?;
    let (resolution, lines) = derive::petty_cash_lines(tx, document)?;
    let mut e = NewEntry::new(semester, EntryKind::PettyCashSpend, &date);
    e.document_id = Some(document);
    e.resolution_id = Some(resolution);
    push(&mut e, lines, None);
    let entry = post_entry(tx, &e, now)?;
    tx.execute(
        "UPDATE petty_cash_voucher SET entry_id = ?1 WHERE id = ?2",
        [entry, voucher_id],
    )?;
    Ok(entry)
}

/// Moves money between funds as a resolution states it (exact
/// amount per fund). `moves` lists (fund, signed amount) and must net to zero.
pub fn fund_transfer(
    tx: &Transaction,
    semester_id: i64,
    resolution_id: i64,
    date: &str,
    moves: &[(i64, i64)],
    now: &str,
) -> R<i64> {
    let mut e = NewEntry::new(semester_id, EntryKind::FundTransfer, date);
    e.resolution_id = Some(resolution_id);
    for &(fund, amount) in moves {
        e.lines.push(NewLine {
            fund_id: Some(fund),
            amount,
            ..Default::default()
        });
    }
    post_entry(tx, &e, now)
}

/// Bank interest (positive) or charges (negative), booked to one fund.
#[allow(clippy::too_many_arguments)]
pub fn bank_adjustment(
    tx: &Transaction,
    semester_id: i64,
    bank_id: i64,
    fund_id: i64,
    amount: i64,
    date: &str,
    reference: Option<&str>,
    now: &str,
) -> R<i64> {
    let mut e = NewEntry::new(semester_id, EntryKind::BankAdjustment, date);
    e.reference = reference.map(str::to_owned);
    e.lines.push(NewLine {
        fund_id: Some(fund_id),
        location_id: Some(bank_id),
        amount,
        ..Default::default()
    });
    post_entry(tx, &e, now)
}

fn roll_forward(
    tx: &Transaction,
    kind: EntryKind,
    semester_id: i64,
    next_semester_id: i64,
    date: &str,
    now: &str,
) -> R<Option<i64>> {
    let role = if kind == EntryKind::SemesterClose {
        "previous_semester"
    } else {
        "previous_administration"
    };
    let target = derive::role_fund(tx, next_semester_id, role)?;
    let balances: Vec<(i64, i64)> = {
        let mut stmt = tx.prepare(
            "SELECT fund_id, balance FROM fund_balance
              WHERE semester_id = ?1 AND balance <> 0 ORDER BY fund_id",
        )?;
        let rows = stmt.query_map([semester_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    let entry = if balances.is_empty() {
        None
    } else {
        let mut e = NewEntry::new(semester_id, kind, date);
        let mut total = 0;
        for (fund, balance) in balances {
            total += balance;
            e.lines.push(NewLine {
                fund_id: Some(fund),
                amount: -balance,
                ..Default::default()
            });
        }
        e.lines.push(NewLine {
            fund_id: Some(target),
            amount: total,
            ..Default::default()
        });
        Some(post_entry(tx, &e, now)?)
    };
    tx.execute(
        "UPDATE semester SET status = 'closed', closed_at = ?1 WHERE id = ?2",
        params![now, semester_id],
    )?;
    tx.execute(
        "UPDATE semester SET status = 'open' WHERE id = ?1",
        [next_semester_id],
    )?;
    Ok(entry)
}

/// Closes a semester: every fund's balance moves into the next semester's
/// "Funds from the Previous Semester", this semester locks and the next one
/// opens. The next semester and its funds must already exist.
pub fn close_semester(
    tx: &Transaction,
    semester_id: i64,
    next_semester_id: i64,
    date: &str,
    now: &str,
) -> R<Option<i64>> {
    roll_forward(
        tx,
        EntryKind::SemesterClose,
        semester_id,
        next_semester_id,
        date,
        now,
    )
}

/// Officer turnover: like a semester close, but everything rolls into the
/// next administration's restricted Previous Administration fund.
pub fn turnover(
    tx: &Transaction,
    semester_id: i64,
    next_semester_id: i64,
    date: &str,
    now: &str,
) -> R<Option<i64>> {
    roll_forward(
        tx,
        EntryKind::Turnover,
        semester_id,
        next_semester_id,
        date,
        now,
    )
}

/// Storno: undoes an entry with its exact mirror, payments included. The
/// original stays in the journal, linked to the reversal. Posted in the
/// semester that is open now; if the original's semester is closed, its fund
/// lines come back out of this semester's carried-forward fund. A reversal
/// cannot itself be reversed: to undo one, post the entry again.
pub fn reverse_entry(
    tx: &Transaction,
    entry_id: i64,
    date: &str,
    reason: &str,
    recorded_by: &str,
    now: &str,
) -> R<i64> {
    let semester: i64 = tx
        .query_row("SELECT id FROM semester WHERE status = 'open'", [], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| rule("no semester is open"))?;
    let mut e = NewEntry::new(semester, EntryKind::Reversal, date);
    e.reverses_entry_id = Some(entry_id);
    // The reversal belongs to the same expense and resolution as the
    // original, so per-expense sums (net released) include it.
    let (expense, resolution): (Option<i64>, Option<i64>) = tx
        .query_row(
            "SELECT expense_id, resolution_id FROM journal_entry WHERE id = ?1",
            [entry_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rule(format!("entry {entry_id} does not exist")))?;
    e.expense_id = expense;
    e.resolution_id = resolution;
    e.reason = Some(reason.to_owned());
    e.recorded_by = Some(recorded_by.to_owned());
    post_entry(tx, &e, now)
}

/// Corrects a collection keyed wrong (PHP 100 for 1,000, the wrong member,
/// the wrong note): reverses the original and records the collection as it
/// should have been, in one step. Both succeed or neither does. The new entry
/// and receipt record point at the ones they replace. Returns (reversal,
/// replacement).
pub fn correct_collection(
    tx: &Transaction,
    original_entry: i64,
    corrected: &Collection,
    reason: &str,
    recorded_by: &str,
    now: &str,
) -> R<(i64, i64)> {
    let receipt: i64 = tx
        .query_row(
            "SELECT id FROM collection_receipt WHERE entry_id = ?1",
            [original_entry],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| {
            rule(format!(
                "entry {original_entry} is not a booklet collection"
            ))
        })?;
    tx.execute_batch("SAVEPOINT correct_collection")?;
    let result = reverse_entry(tx, original_entry, corrected.date, reason, recorded_by, now)
        .and_then(|reversal| {
            let replacement = collect(tx, corrected, Some((original_entry, receipt)), now)?;
            Ok((reversal, replacement))
        });
    match result {
        Ok(ids) => {
            tx.execute_batch("RELEASE correct_collection")?;
            Ok(ids)
        }
        Err(e) => {
            tx.execute_batch("ROLLBACK TO correct_collection; RELEASE correct_collection")?;
            Err(e)
        }
    }
}

/// Returns what a closed expense leaves of its budget to its funds, free to
/// budget again. Returns the entry, or `None` when nothing is left.
///
/// One resolution has one DV, so whatever that resolution budgeted and the
/// expense did not spend can't be used anymore. Budget that another resolution
/// or the development plan gave the project stays, and so does what the
/// project's other expenses still have to release.
pub fn close_out(tx: &Transaction, expense_id: i64, date: &str, now: &str) -> R<Option<i64>> {
    let semester = expense_semester(tx, expense_id)?;
    let (project, project_name): (i64, String) = tx.query_row(
        "SELECT p.id, p.name FROM expense x JOIN project p ON p.id = x.project_id WHERE x.id = ?1",
        [expense_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let lines: Vec<(i64, i64)> = tx
        .prepare(
            "SELECT fund_id, MIN(MAX(share, by_resolution) - spent, remaining - waiting) AS leftover FROM (
                 SELECT r.fund_id, r.remaining,
                        COALESCE((SELECT s.amount FROM expense_fund_share s
                                   WHERE s.expense_id = x.id AND s.fund_id = r.fund_id), 0) AS share,
                        COALESCE((SELECT SUM(l.amount) FROM allocation_line l
                                    JOIN allocation_entry a ON a.id = l.entry_id
                                   WHERE a.resolution_id = x.resolution_id AND l.project_id = x.project_id
                                     AND l.fund_id = r.fund_id), 0) AS by_resolution,
                        COALESCE((SELECT -SUM(l.amount) FROM journal_line l
                                    JOIN journal_entry e ON e.id = l.entry_id
                                   WHERE e.expense_id = x.id AND l.fund_id = r.fund_id), 0) AS spent,
                        COALESCE((SELECT SUM(s.amount) FROM expense_fund_share s
                                    JOIN expense o ON o.id = s.expense_id
                                   WHERE o.project_id = x.project_id AND o.id <> x.id
                                     AND s.fund_id = r.fund_id
                                     AND o.released_on IS NULL AND o.cancelled_on IS NULL), 0) AS waiting
                   FROM expense x JOIN project_fund_remaining r ON r.project_id = x.project_id
                  WHERE x.id = ?1)
              WHERE leftover > 0 ORDER BY fund_id",
        )?
        .query_map([expense_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if lines.is_empty() {
        return Ok(None);
    }
    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, expense_id, memo, created_at)
         VALUES (?1, 'closeout', ?2, ?3, ?4, ?5)",
        params![
            semester,
            date,
            expense_id,
            format!("Left over from {project_name}"),
            now
        ],
    )?;
    let entry = tx.last_insert_rowid();
    for (fund, amount) in lines {
        tx.execute(
            "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount) VALUES (?1, ?2, ?3, ?4)",
            params![entry, project, fund, -amount],
        )?;
    }
    Ok(Some(entry))
}

/// [`close_out`] for every expense that closed before OrgFin did it on
/// closing. Runs once, as part of a migration.
pub(crate) fn close_out_past(tx: &Transaction) -> rusqlite::Result<()> {
    let closed: Vec<(i64, String, String)> = tx
        .prepare(
            "SELECT id, closed_on, strftime('%Y-%m-%dT%H:%M:%SZ', 'now') FROM expense
              WHERE closed_on IS NOT NULL AND cancelled_on IS NULL ORDER BY closed_on, id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (id, date, now) in closed {
        close_out(tx, id, &date, &now).map_err(|e| {
            rusqlite::Error::ToSqlConversionFailure(format!("closing expense {id}: {e}").into())
        })?;
    }
    Ok(())
}

/// A member's enrollment for the semester, charged the mandatory fee items
/// plus the optional ones listed. The charge per item is the item's total. The
/// course and track are the member's own, as of now.
pub fn enroll_member(
    tx: &Transaction,
    semester_id: i64,
    member_id: i64,
    optional_items: &[i64],
    session_id: Option<i64>,
    year_level: Option<&str>,
    enrolled_on: &str,
) -> R<i64> {
    tx.execute(
        "INSERT INTO enrollment (semester_id, member_id, year_level, enrolled_on, session_id,
                                 course_id, track_id, track)
         SELECT ?1, id, ?3, ?4, ?5, course_id, track_id, track FROM member WHERE id = ?2",
        params![semester_id, member_id, year_level, enrolled_on, session_id],
    )?;
    let enrollment = tx.last_insert_rowid();
    let items: Vec<(i64, bool)> = {
        let mut stmt = tx.prepare(
            "SELECT id, optional FROM fee_item WHERE semester_id = ?1 ORDER BY sort_order, id",
        )?;
        let rows = stmt.query_map([semester_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for &id in optional_items {
        if !items.iter().any(|&(item, optional)| item == id && optional) {
            return Err(rule(format!(
                "fee item {id} is not an optional item of this semester"
            )));
        }
    }
    for (item, optional) in items {
        if optional && !optional_items.contains(&item) {
            continue;
        }
        tx.execute(
            "INSERT INTO enrollment_charge (enrollment_id, fee_item_id, amount)
             SELECT ?1, ?2, SUM(amount) FROM fee_part WHERE fee_item_id = ?2",
            params![enrollment, item],
        )?;
    }
    Ok(enrollment)
}

/// A fee promissory note under the semester's policy (40% minimum, one month).
#[derive(Debug, Clone)]
pub struct FeeNote<'a> {
    pub enrollment_id: i64,
    pub issued_on: &'a str,
    /// Defaults to `issued_on` plus the policy term.
    pub due_on: Option<&'a str>,
    pub reason: &'a str,
    pub explanation: Option<&'a str>,
    pub documents_verified: bool,
    pub approved_by: &'a str,
}

/// Issues a fee note for what the member still owes. Refused when the member
/// has not paid the policy minimum or the semester's cap is reached.
pub fn issue_fee_note(tx: &Transaction, n: &FeeNote, now: &str) -> R<i64> {
    type Row = (i64, i64, i64, i64, Option<i64>, i64, i64);
    let (semester, member, charged, paid, expected, cap_bp, min_bp): Row = tx
        .query_row(
            "SELECT b.semester_id, b.member_id, b.charged, b.paid, s.expected_members,
                    s.pn_cap_bp, s.pn_min_payment_bp
               FROM enrollment_balance b JOIN semester s ON s.id = b.semester_id
              WHERE b.enrollment_id = ?1",
            [n.enrollment_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| rule(format!("enrollment {} does not exist", n.enrollment_id)))?;
    let owed = charged - paid;
    if owed <= 0 {
        return Err(rule("nothing is owed on this enrollment"));
    }
    let minimum = rules::min_share(charged, min_bp);
    if paid < minimum {
        return Err(rule(format!(
            "the member must pay at least {minimum} before a promissory note (paid {paid})"
        )));
    }
    let expected = expected.ok_or_else(|| rule("set the semester's expected headcount first"))?;
    let cap = expected * cap_bp / 10_000;
    let issued: i64 = tx.query_row(
        "SELECT COUNT(*) FROM promissory_note
          WHERE semester_id = ?1 AND kind = 'fee' AND imported = 0 AND status <> 'void'",
        [semester],
        |r| r.get(0),
    )?;
    if issued >= cap {
        return Err(rule(format!(
            "the promissory note cap for this semester ({cap}) is reached"
        )));
    }
    let due_on = note_due(tx, semester, n.issued_on, n.due_on)?;
    tx.execute(
        "INSERT INTO promissory_note (member_id, semester_id, kind, enrollment_id, amount, issued_on, due_on,
                                      reason, explanation, documents_verified, approved_by, created_at)
         VALUES (?1, ?2, 'fee', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            member,
            semester,
            n.enrollment_id,
            owed,
            n.issued_on,
            due_on,
            n.reason,
            n.explanation,
            n.documents_verified,
            n.approved_by,
            now
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

/// A promissory note for fines, under the semester's policy.
#[derive(Debug, Clone)]
pub struct FinesNote<'a> {
    pub semester_id: i64,
    /// Fines of one member, all still owed.
    pub fines: &'a [i64],
    pub issued_on: &'a str,
    /// Defaults to `issued_on` plus the policy term.
    pub due_on: Option<&'a str>,
    pub reason: &'a str,
    pub explanation: Option<&'a str>,
    pub documents_verified: bool,
    pub approved_by: &'a str,
}

/// Issues a note for what is still owed on some of a member's fines. The
/// minimum payment and the cap are about the fee, so neither applies here.
pub fn issue_fines_note(tx: &Transaction, n: &FinesNote, now: &str) -> R<i64> {
    let mut member = None;
    let mut amount = 0i64;
    for fine in n.fines {
        // Refuses a fine that is paid, waived or already on a note.
        let (owed, _) = derive::fine_lines(tx, *fine, n.semester_id)?;
        let whose: i64 = tx.query_row("SELECT member_id FROM fine WHERE id = ?1", [fine], |r| {
            r.get(0)
        })?;
        if *member.get_or_insert(whose) != whose {
            return Err(rule("a note covers the fines of one member"));
        }
        amount += owed;
    }
    let member = member.ok_or_else(|| rule("choose at least one fine"))?;
    let due_on = note_due(tx, n.semester_id, n.issued_on, n.due_on)?;
    tx.execute(
        "INSERT INTO promissory_note (member_id, semester_id, kind, amount, issued_on, due_on, reason,
                                      explanation, documents_verified, approved_by, created_at)
         VALUES (?1, ?2, 'fines', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            member,
            n.semester_id,
            amount,
            n.issued_on,
            due_on,
            n.reason,
            n.explanation,
            n.documents_verified,
            n.approved_by,
            now
        ],
    )?;
    let note = tx.last_insert_rowid();
    for fine in n.fines {
        tx.execute(
            "INSERT INTO promissory_note_fine (promissory_note_id, fine_id) VALUES (?1, ?2)",
            [note, *fine],
        )?;
    }
    Ok(note)
}

/// The day a note falls due: the one given, or the policy term after issuing.
fn note_due(tx: &Transaction, semester: i64, issued_on: &str, due_on: Option<&str>) -> R<String> {
    if let Some(d) = due_on {
        return Ok(d.to_owned());
    }
    Ok(tx.query_row(
        "SELECT date(?1, '+' || pn_term_months || ' months', 'floor') FROM semester WHERE id = ?2",
        params![issued_on, semester],
        |r| r.get(0),
    )?)
}

/// A note from the books kept before OrgFin. Its parts say which funds an
/// on-time payment goes to, and must add up to what is still owed.
#[derive(Debug, Clone)]
pub struct OldNote<'a> {
    pub member_id: i64,
    pub semester_id: i64,
    pub fee: i64,
    pub shirt: i64,
    pub fines: i64,
    pub issued_on: &'a str,
    pub due_on: &'a str,
    pub reference: Option<&'a str>,
}

/// Records an old note as still open. It is a promise, so no money moves.
pub fn import_note(tx: &Transaction, n: &OldNote, now: &str) -> R<i64> {
    if n.fee < 0 || n.shirt < 0 || n.fines < 0 {
        return Err(rule("a part of a note can't be negative"));
    }
    let kind = if n.fee + n.shirt > 0 { "fee" } else { "fines" };
    tx.execute(
        "INSERT INTO promissory_note (member_id, semester_id, kind, amount, issued_on, due_on, imported,
                                      import_fee_amount, import_shirt_amount, import_fines_amount,
                                      import_reference, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8, ?9, ?10, ?11)",
        params![
            n.member_id,
            n.semester_id,
            kind,
            n.fee + n.shirt + n.fines,
            n.issued_on,
            n.due_on,
            n.fee,
            n.shirt,
            n.fines,
            n.reference,
            now
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

/// Where the money of a note goes if it is paid on `paid_on`: funds and
/// amounts, before anything is posted.
pub fn note_route(
    tx: &Transaction,
    note_id: i64,
    paid_on: &str,
    semester_id: i64,
) -> R<Vec<(i64, i64)>> {
    let (_, lines) = derive::note_lines(tx, note_id, paid_on, semester_id)?;
    let mut out: Vec<(i64, i64)> = Vec::new();
    for l in lines {
        let Some(fund) = l.fund_id else { continue };
        match out.iter_mut().find(|(f, _)| *f == fund) {
            Some((_, sum)) => *sum += l.amount,
            None => out.push((fund, l.amount)),
        }
    }
    Ok(out)
}

/// Changes which optional items an enrollment is charged. Allowed only while
/// nothing is paid on it, counting reversed payments as unpaid.
pub fn set_optional_items(tx: &Transaction, enrollment_id: i64, optional_items: &[i64]) -> R<()> {
    let (semester, paid): (i64, i64) = tx
        .query_row(
            "SELECT semester_id, paid FROM enrollment_balance WHERE enrollment_id = ?1",
            [enrollment_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rule(format!("enrollment {enrollment_id} does not exist")))?;
    let noted: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM promissory_note WHERE enrollment_id = ?1 AND status <> 'void')",
        [enrollment_id],
        |r| r.get(0),
    )?;
    if paid != 0 || noted {
        return Err(rule(
            "the items of an enrollment are fixed once something is paid or promised on it",
        ));
    }
    tx.execute(
        "DELETE FROM enrollment_charge
          WHERE enrollment_id = ?1 AND fee_item_id IN (SELECT id FROM fee_item WHERE optional = 1)",
        [enrollment_id],
    )?;
    for item in optional_items {
        let added = tx.execute(
            "INSERT INTO enrollment_charge (enrollment_id, fee_item_id, amount)
             SELECT ?1, i.id, SUM(p.amount) FROM fee_item i JOIN fee_part p ON p.fee_item_id = i.id
              WHERE i.id = ?2 AND i.semester_id = ?3 AND i.optional = 1 GROUP BY i.id",
            params![enrollment_id, item, semester],
        )?;
        if added == 0 {
            return Err(rule(format!(
                "fee item {item} is not an optional item of this semester"
            )));
        }
    }
    Ok(())
}
