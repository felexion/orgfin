// SPDX-License-Identifier: GPL-3.0-or-later
//! Derives the journal lines that a money event must produce, from the
//! records it refers to.
//!
//! The same functions serve two callers: the intent API in [`crate::postings`]
//! uses them to build entries, and [`crate::ledger::post_entry`] uses them to
//! re-derive what an entry should contain and refuse one that differs. An
//! entry that balances but sends shirt money to the Student Activities Fund,
//! or splits a payment at the wrong ratio, is rejected.

use rusqlite::{params, OptionalExtension, Transaction};

use crate::ledger::LedgerError;
use crate::rules;

/// One expected journal line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Derived {
    pub fund_id: Option<i64>,
    pub location_id: Option<i64>,
    pub fee_part_id: Option<i64>,
    pub amount: i64,
}

type R<T> = Result<T, LedgerError>;

fn rule(msg: impl Into<String>) -> LedgerError {
    LedgerError::Rule(msg.into())
}

pub(crate) fn cash_on_hand(tx: &Transaction) -> R<i64> {
    tx.query_row(
        "SELECT id FROM location WHERE kind = 'cash_on_hand'",
        [],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| rule("no Cash on Hand location is set up"))
}

pub(crate) fn location_kind(tx: &Transaction, location_id: i64) -> R<String> {
    tx.query_row(
        "SELECT kind FROM location WHERE id = ?1",
        [location_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| rule(format!("location {location_id} does not exist")))
}

/// The fund that plays `role` in `semester_id` (overdue_promissory, fines,
/// tshirt, previous_semester, previous_administration).
pub(crate) fn role_fund(tx: &Transaction, semester_id: i64, role: &str) -> R<i64> {
    tx.query_row(
        "SELECT id FROM fund WHERE semester_id = ?1 AND role = ?2",
        params![semester_id, role],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| rule(format!("this semester has no fund with the role {role}")))
}

/// What a payment of `amount` toward an enrollment must post: pro rata over
/// what is still outstanding on each fee part. When the payment clears the
/// balance, that is exactly each part's remainder; at the table it is pro
/// rata over the full charge. A part whose fund belongs to a closed semester
/// is paid into the current semester's fund made from the same template.
pub(crate) fn enrollment_lines(
    tx: &Transaction,
    enrollment_id: i64,
    amount: i64,
    entry_semester: i64,
) -> R<Vec<Derived>> {
    if amount <= 0 {
        return Err(rule("a payment must be more than zero"));
    }
    let (charged, paid): (i64, i64) = tx
        .query_row(
            "SELECT charged, paid FROM enrollment_balance WHERE enrollment_id = ?1",
            [enrollment_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rule(format!("enrollment {enrollment_id} does not exist")))?;
    if amount > charged - paid {
        return Err(rule(format!(
            "payment {amount} is more than the {} still owed on this enrollment",
            charged - paid
        )));
    }
    let mut stmt = tx.prepare(
        "SELECT fp.id, fp.fund_id, f.semester_id, f.template_id, pp.part_amount - pp.paid
           FROM enrollment_part_paid pp
           JOIN fee_part fp ON fp.id = pp.fee_part_id
           JOIN fee_item fi ON fi.id = fp.fee_item_id
           JOIN fund f      ON f.id = fp.fund_id
          WHERE pp.enrollment_id = ?1
          ORDER BY fi.sort_order, fi.id, fp.sort_order, fp.id",
    )?;
    let parts: Vec<(i64, i64, i64, Option<i64>, i64)> = stmt
        .query_map([enrollment_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    let outstanding: Vec<i64> = parts.iter().map(|p| p.4.max(0)).collect();
    if amount > outstanding.iter().sum::<i64>() {
        return Err(rule(
            "payment is more than what is outstanding on the fee parts",
        ));
    }
    let shares = rules::pro_rata(amount, &outstanding)
        .ok_or_else(|| rule("nothing is outstanding on the fee parts"))?;
    let cash = cash_on_hand(tx)?;
    let mut out = Vec::new();
    for ((part_id, fund_id, fund_sem, template, _), share) in parts.into_iter().zip(shares) {
        if share == 0 {
            continue;
        }
        if fund_sem == entry_semester {
            out.push(Derived {
                fund_id: Some(fund_id),
                location_id: Some(cash),
                fee_part_id: Some(part_id),
                amount: share,
            });
        } else {
            let mapped: Option<i64> = match template {
                Some(t) => tx
                    .query_row(
                        "SELECT id FROM fund WHERE semester_id = ?1 AND template_id = ?2",
                        params![entry_semester, t],
                        |r| r.get(0),
                    )
                    .optional()?,
                None => None,
            };
            let fund = mapped.ok_or_else(|| {
                rule("the fee part's fund has no counterpart in the current semester")
            })?;
            out.push(Derived {
                fund_id: Some(fund),
                location_id: Some(cash),
                fee_part_id: Some(part_id),
                amount: share,
            });
        }
    }
    Ok(out)
}

/// What paying promissory note `note_id` on `paid_on` must post, and the
/// amount (notes are paid in full, once). Late: everything to the Overdue
/// Promissory Payment Fund. On time: a fee note pays its enrollment's
/// outstanding parts, a fines note goes to the Fines Fund, and an imported
/// note is split by its components.
pub(crate) fn note_lines(
    tx: &Transaction,
    note_id: i64,
    paid_on: &str,
    entry_semester: i64,
) -> R<(i64, Vec<Derived>)> {
    type Row = (
        String,
        Option<i64>,
        i64,
        String,
        String,
        bool,
        Option<i64>,
        Option<i64>,
        Option<i64>,
    );
    let (kind, enrollment, amount, due_on, status, imported, fee, shirt, fines): Row = tx
        .query_row(
            "SELECT kind, enrollment_id, amount, due_on, status, imported,
                    import_fee_amount, import_shirt_amount, import_fines_amount
               FROM promissory_note WHERE id = ?1",
            [note_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| rule(format!("promissory note {note_id} does not exist")))?;
    if status != "open" {
        return Err(rule(format!(
            "promissory note {note_id} is {status}, not open"
        )));
    }
    let cash = cash_on_hand(tx)?;
    let line = |fund: i64, amt: i64| Derived {
        fund_id: Some(fund),
        location_id: Some(cash),
        fee_part_id: None,
        amount: amt,
    };

    if paid_on > due_on.as_str() {
        let overdue = role_fund(tx, entry_semester, "overdue_promissory")?;
        return Ok((amount, vec![line(overdue, amount)]));
    }
    if imported {
        let parts = [
            ("previous_semester", fee.unwrap_or(0)),
            ("tshirt", shirt.unwrap_or(0)),
            ("fines", fines.unwrap_or(0)),
        ];
        if parts.iter().map(|p| p.1).sum::<i64>() != amount {
            return Err(rule(
                "an imported note's fee, shirt and fines amounts must add up to the note",
            ));
        }
        let mut out = Vec::new();
        for (role, amt) in parts {
            if amt > 0 {
                out.push(line(role_fund(tx, entry_semester, role)?, amt));
            }
        }
        return Ok((amount, out));
    }
    match (kind.as_str(), enrollment) {
        ("fee", Some(en)) => Ok((amount, enrollment_lines(tx, en, amount, entry_semester)?)),
        ("fines", _) => Ok((
            amount,
            vec![line(role_fund(tx, entry_semester, "fines")?, amount)],
        )),
        _ => Err(rule("a fee note needs its enrollment")),
    }
}

/// What paying fine `fine_id` must post: what is still due on it, to the
/// Fines Fund. A fine on a promissory note is paid through the note.
pub(crate) fn fine_lines(
    tx: &Transaction,
    fine_id: i64,
    entry_semester: i64,
) -> R<(i64, Vec<Derived>)> {
    let due: i64 = tx
        .query_row(
            "SELECT amount FROM fine_due WHERE fine_id = ?1",
            [fine_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule(format!("fine {fine_id} does not exist")))?;
    let covered: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM promissory_note_fine pf JOIN promissory_note n ON n.id = pf.promissory_note_id
                             WHERE pf.fine_id = ?1 AND n.status <> 'void')",
            [fine_id],
            |r| r.get(0),
        )?;
    if covered {
        return Err(rule(
            "this fine is on a promissory note, so it is paid through the note",
        ));
    }
    let paid: i64 = tx.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM payment WHERE fine_id = ?1",
        [fine_id],
        |r| r.get(0),
    )?;
    let outstanding = due - paid;
    if outstanding <= 0 {
        return Err(rule("this fine is already paid or waived"));
    }
    let fund = role_fund(tx, entry_semester, "fines")?;
    let cash = cash_on_hand(tx)?;
    Ok((
        outstanding,
        vec![Derived {
            fund_id: Some(fund),
            location_id: Some(cash),
            fee_part_id: None,
            amount: outstanding,
        }],
    ))
}

/// Other income (IGP, rentals, monetization): the category's split rule
/// applied to this semester's funds.
pub(crate) fn category_lines(
    tx: &Transaction,
    category_id: i64,
    amount: i64,
    location_id: i64,
    semester_id: i64,
) -> R<Vec<Derived>> {
    if amount <= 0 {
        return Err(rule("income must be more than zero"));
    }
    let kind: String = tx
        .query_row(
            "SELECT kind FROM income_category WHERE id = ?1",
            [category_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule(format!("income category {category_id} does not exist")))?;
    if kind != "other" {
        return Err(rule(format!(
            "{kind} income is recorded against an enrollment, note or fine, not as a lump sum"
        )));
    }
    let mut stmt = tx.prepare(
        "SELECT f.id, s.share_bp
           FROM income_category_split s
           LEFT JOIN fund f ON f.template_id = s.fund_template_id AND f.semester_id = ?2
          WHERE s.category_id = ?1
          ORDER BY s.sort_order, s.fund_template_id",
    )?;
    let rows: Vec<(Option<i64>, i64)> = stmt
        .query_map(params![category_id, semester_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    if rows.iter().map(|r| r.1).sum::<i64>() != 10_000 {
        return Err(rule("the category's fund shares must add up to 100%"));
    }
    let bps: Vec<i64> = rows.iter().map(|r| r.1).collect();
    let shares =
        rules::pro_rata(amount, &bps).ok_or_else(|| rule("the category has no fund shares"))?;
    let mut out = Vec::new();
    for ((fund, _), share) in rows.into_iter().zip(shares) {
        let fund =
            fund.ok_or_else(|| rule("a fund in the category's rule does not exist this semester"))?;
        if share != 0 {
            out.push(Derived {
                fund_id: Some(fund),
                location_id: Some(location_id),
                fee_part_id: None,
                amount: share,
            });
        }
    }
    Ok(out)
}

/// Fund shares of an expense, ordered by fund, after checking that they add
/// up to the DV total.
pub(crate) fn expense_shares(tx: &Transaction, expense_id: i64) -> R<Vec<(i64, i64)>> {
    let mut stmt = tx.prepare(
        "SELECT fund_id, amount FROM expense_fund_share WHERE expense_id = ?1 ORDER BY fund_id",
    )?;
    let shares: Vec<(i64, i64)> = stmt
        .query_map([expense_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if shares.is_empty() {
        return Err(rule("the expense has no fund shares"));
    }
    let dv_total: i64 = tx.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM expense_line WHERE expense_id = ?1",
        [expense_id],
        |r| r.get(0),
    )?;
    let share_total: i64 = shares.iter().map(|s| s.1).sum();
    if share_total != dv_total {
        return Err(rule(format!(
            "fund shares total {share_total} but the DV lines total {dv_total}"
        )));
    }
    Ok(shares)
}

struct ExpenseState {
    resolution_id: Option<i64>,
    signed: bool,
    withdrawn: bool,
    released: bool,
    cancelled: bool,
}

fn expense_state(tx: &Transaction, expense_id: i64) -> R<ExpenseState> {
    tx.query_row(
        "SELECT resolution_id, dv_signed_on IS NOT NULL, withdrawn_on IS NOT NULL,
                released_on IS NOT NULL, cancelled_on IS NOT NULL
           FROM expense WHERE id = ?1",
        [expense_id],
        |r| {
            Ok(ExpenseState {
                resolution_id: r.get(0)?,
                signed: r.get(1)?,
                withdrawn: r.get(2)?,
                released: r.get(3)?,
                cancelled: r.get(4)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| rule(format!("expense {expense_id} does not exist")))
}

/// Net cash out of each fund for an expense so far (releases minus returns).
fn released_net(tx: &Transaction, expense_id: i64) -> R<i64> {
    Ok(tx.query_row(
        "SELECT -COALESCE(SUM(l.amount), 0) FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
          WHERE e.expense_id = ?1 AND l.fund_id IS NOT NULL",
        [expense_id],
        |r| r.get(0),
    )?)
}

/// The release: each fund charged exactly its share, from Cash on Hand. Also
/// returns the resolution the entry must cite.
pub(crate) fn release_lines(tx: &Transaction, expense_id: i64) -> R<(i64, Vec<Derived>)> {
    let st = expense_state(tx, expense_id)?;
    if st.cancelled {
        return Err(rule("the expense is cancelled"));
    }
    if !st.signed {
        return Err(rule("the DV must be signed before release"));
    }
    if st.released || released_net(tx, expense_id)? != 0 {
        return Err(rule("the expense is already released"));
    }
    let resolution = st
        .resolution_id
        .ok_or_else(|| rule("the expense has no resolution"))?;
    let cash = cash_on_hand(tx)?;
    let lines = expense_shares(tx, expense_id)?
        .into_iter()
        .map(|(fund, amt)| Derived {
            fund_id: Some(fund),
            location_id: Some(cash),
            fee_part_id: None,
            amount: -amt,
        })
        .collect();
    Ok((resolution, lines))
}

/// The bank withdrawal for an expense: the DV total, bank to Cash on Hand.
pub(crate) fn withdrawal_lines(tx: &Transaction, expense_id: i64, bank_id: i64) -> R<Vec<Derived>> {
    let st = expense_state(tx, expense_id)?;
    if !st.signed {
        return Err(rule("the DV must be signed before withdrawing cash"));
    }
    if st.withdrawn || st.released || st.cancelled {
        return Err(rule(
            "cash for this expense has already been withdrawn or released",
        ));
    }
    if location_kind(tx, bank_id)? != "bank" {
        return Err(rule("a withdrawal must come from a bank account"));
    }
    let total: i64 = expense_shares(tx, expense_id)?.iter().map(|s| s.1).sum();
    let cash = cash_on_hand(tx)?;
    Ok(vec![
        Derived {
            fund_id: None,
            location_id: Some(bank_id),
            fee_part_id: None,
            amount: -total,
        },
        Derived {
            fund_id: None,
            location_id: Some(cash),
            fee_part_id: None,
            amount: total,
        },
    ])
}

/// The cash return after liquidation: released minus receipts, back to each
/// fund in proportion to its share.
pub(crate) fn cash_return_lines(tx: &Transaction, expense_id: i64) -> R<Vec<Derived>> {
    let st = expense_state(tx, expense_id)?;
    if !st.released {
        return Err(rule("nothing has been released for this expense"));
    }
    let added: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM expense WHERE parent_expense_id = ?1 AND cancelled_on IS NULL)",
        [expense_id],
        |r| r.get(0),
    )?;
    if added {
        return Err(rule(
            "an expense with an additional payment is spent in full, so no cash comes back",
        ));
    }
    let net = released_net(tx, expense_id)?;
    let receipts: i64 = tx.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE expense_id = ?1",
        [expense_id],
        |r| r.get(0),
    )?;
    let back = net - receipts;
    if back <= 0 {
        return Err(rule(format!(
            "no cash to return: released {net}, receipts {receipts}; an overrun needs a new resolution"
        )));
    }
    let shares = expense_shares(tx, expense_id)?;
    let weights: Vec<i64> = shares.iter().map(|s| s.1).collect();
    let split =
        rules::pro_rata(back, &weights).ok_or_else(|| rule("the expense has no fund shares"))?;
    let cash = cash_on_hand(tx)?;
    Ok(shares
        .into_iter()
        .zip(split)
        .filter(|(_, v)| *v != 0)
        .map(|((fund, _), v)| Derived {
            fund_id: Some(fund),
            location_id: Some(cash),
            fee_part_id: None,
            amount: v,
        })
        .collect())
}

/// What a petty cash voucher takes: its lines' total, out of Petty Cash and
/// its fund. Refused above what is left of the budget that a resolution set.
/// Also returns the resolution that last put this fund in petty cash.
pub(crate) fn petty_cash_lines(tx: &Transaction, document_id: i64) -> R<(i64, Vec<Derived>)> {
    let (project, fund, posted, amount): (i64, i64, bool, i64) = tx
        .query_row(
            "SELECT project_id, fund_id, entry_id IS NOT NULL,
                    (SELECT COALESCE(SUM(amount), 0) FROM expense_receipt WHERE petty_cash_voucher_id = v.id)
               FROM petty_cash_voucher v WHERE document_id = ?1",
            [document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| rule("petty cash is spent only with a voucher"))?;
    if posted {
        return Err(rule("this petty cash voucher is already paid"));
    }
    if amount <= 0 {
        return Err(rule("a petty cash voucher must be more than zero"));
    }
    let resolution: i64 = tx
        .query_row(
            "SELECT a.resolution_id FROM allocation_entry a JOIN allocation_line l ON l.entry_id = a.id
              WHERE a.kind = 'petty_cash' AND l.project_id = ?1 AND l.fund_id = ?2 AND l.amount > 0
                AND NOT EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id)
              ORDER BY a.id DESC LIMIT 1",
            [project, fund],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule("no resolution has put this fund in petty cash"))?;
    let left: i64 = tx
        .query_row(
            "SELECT remaining FROM project_fund_remaining WHERE project_id = ?1 AND fund_id = ?2",
            [project, fund],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    if amount > left {
        return Err(rule(format!(
            "the voucher is {amount} but the petty cash budget has {left} left"
        )));
    }
    let petty: i64 = tx
        .query_row(
            "SELECT id FROM location WHERE kind = 'petty_cash'",
            [],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule("there is no Petty Cash location"))?;
    Ok((
        resolution,
        vec![Derived {
            fund_id: Some(fund),
            location_id: Some(petty),
            fee_part_id: None,
            amount: -amount,
        }],
    ))
}
