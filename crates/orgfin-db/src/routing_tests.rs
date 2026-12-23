// SPDX-License-Identifier: GPL-3.0-or-later
//! Negative tests for the ledger guard.
//!
//! The app cannot build raw entries (`post_entry` is crate-private), so these
//! tests play the part of a buggy caller inside the crate: each builds an
//! entry that balances and passes every column constraint but is routed
//! wrong, and checks that `post_entry` refuses it. The last few go around
//! Rust entirely with raw SQL to check the triggers.

// Amounts are written as pesos_centavos, e.g. 3_150_00 = PHP 3,150.00.
#![allow(clippy::inconsistent_digit_grouping)]

#[path = "../tests/common/mod.rs"]
mod common;

use common::*;
use rusqlite::{params, Connection, Transaction};

use crate::derive::{self, Derived};
use crate::ledger::{post_entry, EntryKind, LedgerError, NewEntry, NewLine, NewPayment};
use crate::postings::{self, Collection, FeeNote, Opening, Pay};

fn db() -> (Connection, Org, Schedule) {
    let conn = crate::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    (conn, o, s)
}

fn open_books(tx: &Transaction, o: &Org) {
    let at_bank = |fund_id, amount| Opening {
        fund_id,
        location_id: o.bank,
        amount,
    };
    postings::opening_balance(
        tx,
        o.sem,
        "2026-08-10",
        &[
            at_bank(o.prev_admin, 100_000_00),
            at_bank(o.mf, 10_800_00),
            at_bank(o.sa, 73_800_00),
            at_bank(o.pp, 28_800_00),
        ],
        NOW,
    )
    .unwrap();
}

fn enroll(tx: &Transaction, o: &Org, s: &Schedule, student: &str, shirt: bool) -> i64 {
    let m = member(tx, student, "Sample", "Sam");
    let optional: &[i64] = if shirt { &[s.shirt] } else { &[] };
    postings::enroll_member(tx, o.sem, m, optional, None, None, None, "2026-08-12").unwrap()
}

fn pay(tx: &Transaction, o: &Org, receipt: &str, date: &str, item: Pay) -> i64 {
    postings::record_collection(
        tx,
        &Collection {
            semester_id: o.sem,
            date,
            receipt_no: receipt,
            payer_member_id: None,
            payer_name: "payer",
            received_by: None,
            session_id: None,
            category_id: None,
            items: vec![item],
        },
        NOW,
    )
    .unwrap()
}

/// A collection entry with one payment and the given lines.
fn collection(o: &Org, date: &str, payment: NewPayment, lines: &[Derived]) -> NewEntry {
    let mut e = NewEntry::new(o.sem, EntryKind::Income, date);
    e.payments.push(payment);
    e.lines = lines.iter().map(|d| line_of(d, Some(0))).collect();
    e
}

fn line_of(d: &Derived, payment: Option<usize>) -> NewLine {
    NewLine {
        fund_id: d.fund_id,
        location_id: d.location_id,
        amount: d.amount,
        payment,
        fee_part_id: d.fee_part_id,
    }
}

fn misrouted<T: std::fmt::Debug>(r: Result<T, LedgerError>) {
    match r {
        Err(LedgerError::Misrouted { .. }) => {}
        other => panic!("expected Misrouted, got {other:?}"),
    }
}

fn enrollment_payment(enrollment_id: i64, amount: i64) -> NewPayment {
    NewPayment {
        amount,
        enrollment_id: Some(enrollment_id),
        ..Default::default()
    }
}

// --- Collections -----------------------------------------------------------

#[test]
fn shirt_money_into_student_activities_is_refused() {
    let (mut conn, o, s) = db();
    let tx = conn.transaction().unwrap();
    let en = enroll(&tx, &o, &s, "2024-1001", true);
    let good = derive::enrollment_lines(&tx, en, 1_000_00, o.sem).unwrap();
    assert_eq!(good.len(), 6);

    // Shirt 350.00 sent to SA without a fee part: balanced, wrong.
    let mut bad = good.clone();
    let shirt = bad.iter_mut().find(|d| d.fund_id == Some(o.shirt)).unwrap();
    shirt.fund_id = Some(o.sa);
    shirt.fee_part_id = None;
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-08-12", enrollment_payment(en, 1_000_00), &bad),
        NOW,
    ));

    // Same, but still naming the shirt part: Rust refuses before the trigger.
    let mut bad = good.clone();
    bad.iter_mut()
        .find(|d| d.fund_id == Some(o.shirt))
        .unwrap()
        .fund_id = Some(o.sa);
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-08-12", enrollment_payment(en, 1_000_00), &bad),
        NOW,
    ));

    // The correct lines go through.
    post_entry(
        &tx,
        &collection(&o, "2026-08-12", enrollment_payment(en, 1_000_00), &good),
        NOW,
    )
    .unwrap();
    assert_eq!(fund_balance(&tx, o.shirt), 350_00);
    assert_eq!(fund_balance(&tx, o.sa), 205_00);
}

#[test]
fn wrong_fee_ratio_is_refused() {
    let (mut conn, o, s) = db();
    let tx = conn.transaction().unwrap();
    let en = enroll(&tx, &o, &s, "2024-1002", true);

    // 400.00 split over the fee alone (ignoring the shirt in the charge).
    let fee_only: Vec<i64> = s.fee_parts.iter().map(|p| p.2).collect();
    let bad: Vec<Derived> = pro_rata(400_00, &fee_only)
        .into_iter()
        .zip(&s.fee_parts)
        .map(|(amount, p)| Derived {
            fund_id: Some(p.1),
            location_id: Some(o.cash),
            fee_part_id: Some(p.0),
            amount,
        })
        .collect();
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-08-12", enrollment_payment(en, 400_00), &bad),
        NOW,
    ));

    // Off by one centavo between two parts.
    let mut bad = derive::enrollment_lines(&tx, en, 400_00, o.sem).unwrap();
    bad[0].amount += 1;
    bad[1].amount -= 1;
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-08-12", enrollment_payment(en, 400_00), &bad),
        NOW,
    ));

    // Everything into one fund.
    let bad = [Derived {
        fund_id: Some(o.mf),
        location_id: Some(o.cash),
        fee_part_id: None,
        amount: 400_00,
    }];
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-08-12", enrollment_payment(en, 400_00), &bad),
        NOW,
    ));
}

fn fee_note(tx: &Transaction, o: &Org, s: &Schedule) -> (i64, i64) {
    let en = enroll(tx, o, s, "2024-1003", false);
    pay(
        tx,
        o,
        "5001",
        "2026-08-12",
        Pay::Enrollment {
            enrollment_id: en,
            amount: 300_00,
        },
    );
    let note = postings::issue_fee_note(
        tx,
        &FeeNote {
            enrollment_id: en,
            issued_on: "2026-08-12",
            due_on: None,
            reason: "hardship",
            explanation: None,
            documents_verified: true,
            approved_by: "Alex Sample",
        },
        NOW,
    )
    .unwrap();
    (en, note)
}

fn note_payment(note: i64, amount: i64) -> NewPayment {
    NewPayment {
        amount,
        promissory_note_id: Some(note),
        ..Default::default()
    }
}

#[test]
fn late_note_paid_into_fee_parts_is_refused() {
    let (mut conn, o, s) = db();
    let tx = conn.transaction().unwrap();
    let (en, note) = fee_note(&tx, &o, &s);
    let on_time_lines = derive::enrollment_lines(&tx, en, 350_00, o.sem).unwrap();

    // Paid after 2026-09-12 but posted as if on time.
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-10-01", note_payment(note, 350_00), &on_time_lines),
        NOW,
    ));

    // Paid on time but dumped into the Overdue fund.
    let overdue = [Derived {
        fund_id: Some(o.overdue),
        location_id: Some(o.cash),
        fee_part_id: None,
        amount: 350_00,
    }];
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-09-01", note_payment(note, 350_00), &overdue),
        NOW,
    ));

    // Partly paid: notes are paid in full, once.
    let half: Vec<Derived> = derive::enrollment_lines(&tx, en, 175_00, o.sem).unwrap();
    let r = post_entry(
        &tx,
        &collection(&o, "2026-09-01", note_payment(note, 175_00), &half),
        NOW,
    );
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("paid in full")),
        "{r:?}"
    );

    post_entry(
        &tx,
        &collection(&o, "2026-10-01", note_payment(note, 350_00), &overdue),
        NOW,
    )
    .unwrap();
}

#[test]
fn fine_into_income_fund_is_refused() {
    let (mut conn, o, _s) = db();
    let tx = conn.transaction().unwrap();
    let m = member(&tx, "2024-1004", "Sample", "Sam");
    tx.execute(
        "INSERT INTO fine_event (semester_id, name, held_on) VALUES (?1, 'GA', '2026-09-20')",
        [o.sem],
    )
    .unwrap();
    let ev = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO fine (fine_event_id, member_id, missed_sign_in, missed_sign_out) VALUES (?1, ?2, 1, 1)",
        params![ev, m],
    )
    .unwrap();
    let fine = tx.last_insert_rowid();
    let payment = NewPayment {
        amount: 100_00,
        fine_id: Some(fine),
        ..Default::default()
    };
    let bad = [Derived {
        fund_id: Some(o.income),
        location_id: Some(o.cash),
        fee_part_id: None,
        amount: 100_00,
    }];
    misrouted(post_entry(
        &tx,
        &collection(&o, "2026-09-21", payment, &bad),
        NOW,
    ));
}

#[test]
fn other_income_to_the_wrong_fund_is_refused() {
    let (mut conn, o, s) = db();
    let tx = conn.transaction().unwrap();
    let mut e = NewEntry::new(o.sem, EntryKind::Income, "2026-09-01");
    e.income_category_id = Some(s.category_igp);
    e.lines.push(NewLine {
        fund_id: Some(o.sa),
        location_id: Some(o.cash),
        amount: 500_00,
        ..Default::default()
    });
    misrouted(post_entry(&tx, &e, NOW));
    e.income_category_id = None;
    let r = post_entry(&tx, &e, NOW);
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("needs a category")),
        "{r:?}"
    );
}

// --- Expenses --------------------------------------------------------------

type FundOf = fn(&Org) -> i64;

const SHARES: [(FundOf, i64); 3] = [
    (|o| o.mf, 3_150_00),
    (|o| o.sa, 3_415_30),
    (|o| o.pp, 2_716_50),
];

fn multi_fund(tx: &Transaction, o: &Org) -> (i64, i64) {
    let shares: Vec<(i64, i64)> = SHARES.iter().map(|(f, a)| (f(o), *a)).collect();
    let (res, x) = simple_expense(tx, o, "21", &shares);
    postings::withdraw_for_expense(tx, x, o.bank, "2026-11-03", None, NOW).unwrap();
    (res, x)
}

fn release(o: &Org, res: i64, x: i64, lines: &[(i64, i64)]) -> NewEntry {
    let mut e = NewEntry::new(o.sem, EntryKind::Disbursement, "2026-11-04");
    e.resolution_id = Some(res);
    e.expense_id = Some(x);
    for &(fund, amount) in lines {
        e.lines.push(NewLine {
            fund_id: Some(fund),
            location_id: Some(o.cash),
            amount: -amount,
            ..Default::default()
        });
    }
    e
}

#[test]
fn release_split_unlike_the_resolution_is_refused() {
    let (mut conn, o, _s) = db();
    let tx = conn.transaction().unwrap();
    open_books(&tx, &o);
    let (res, x) = multi_fund(&tx, &o);

    // Same 9,281.80 total, wrong per-fund amounts.
    misrouted(post_entry(
        &tx,
        &release(
            &o,
            res,
            x,
            &[(o.mf, 3_230_00), (o.sa, 3_335_30), (o.pp, 2_716_50)],
        ),
        NOW,
    ));
    // Right amounts, one charged to the wrong fund.
    misrouted(post_entry(
        &tx,
        &release(
            &o,
            res,
            x,
            &[(o.mf, 3_150_00), (o.std, 3_415_30), (o.pp, 2_716_50)],
        ),
        NOW,
    ));
    // Right lines, wrong resolution cited.
    let other = resolution(&tx, o.ay, "22", "Another resolution", "2026-10-21");
    let r = post_entry(
        &tx,
        &release(
            &o,
            other,
            x,
            &[(o.mf, 3_150_00), (o.sa, 3_415_30), (o.pp, 2_716_50)],
        ),
        NOW,
    );
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("cites its expense's resolution")),
        "{r:?}"
    );

    post_entry(
        &tx,
        &release(
            &o,
            res,
            x,
            &[(o.mf, 3_150_00), (o.sa, 3_415_30), (o.pp, 2_716_50)],
        ),
        NOW,
    )
    .unwrap();
}

#[test]
fn wrong_withdrawal_and_cash_return_are_refused() {
    let (mut conn, o, _s) = db();
    let tx = conn.transaction().unwrap();
    open_books(&tx, &o);
    let shares: Vec<(i64, i64)> = SHARES.iter().map(|(f, a)| (f(&o), *a)).collect();
    let (_res, x) = simple_expense(&tx, &o, "21", &shares);

    // A withdrawal for more than the DV.
    let mut w = NewEntry::new(o.sem, EntryKind::LocationTransfer, "2026-11-03");
    w.expense_id = Some(x);
    for (loc, amount) in [(o.bank, -13_000_00), (o.cash, 13_000_00)] {
        w.lines.push(NewLine {
            location_id: Some(loc),
            amount,
            ..Default::default()
        });
    }
    misrouted(post_entry(&tx, &w, NOW));

    postings::withdraw_for_expense(&tx, x, o.bank, "2026-11-03", None, NOW).unwrap();
    postings::release_expense(&tx, x, "2026-11-04", NOW).unwrap();
    tx.execute(
        "INSERT INTO expense_receipt (expense_id, receipt_date, particulars, amount, created_at)
         VALUES (?1, '2026-11-07', 'Everything', 869000, ?2)",
        params![x, NOW],
    )
    .unwrap();

    // 591.80 comes back; returning it all to MF balances but is wrong.
    let mut crr = NewEntry::new(o.sem, EntryKind::CashReturn, "2026-11-12");
    crr.expense_id = Some(x);
    crr.lines.push(NewLine {
        fund_id: Some(o.mf),
        location_id: Some(o.cash),
        amount: 591_80,
        ..Default::default()
    });
    misrouted(post_entry(&tx, &crr, NOW));

    // Returning more than was left over.
    crr.lines[0].amount = 800_00;
    misrouted(post_entry(&tx, &crr, NOW));

    let crr = postings::complete_receipts(&tx, x, "2026-11-12", NOW)
        .unwrap()
        .unwrap();
    assert_eq!(
        entry_lines(&tx, crr)
            .iter()
            .map(|l| l.3)
            .collect::<Vec<_>>(),
        pro_rata(591_80, &[3_150_00, 3_415_30, 2_716_50])
    );

    // Receipts freeze once the liquidation report is issued.
    tx.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, data_json, template_pack,
                               template_version, created_at)
         VALUES ('LR', 'TEST-LR-1', 'test', 1, '2026-11-18', '{}', 'jits-default', '0.1.0', ?1)",
        [NOW],
    )
    .unwrap();
    let lr = tx.last_insert_rowid();
    tx.execute(
        "UPDATE expense SET lr_document_id = ?1 WHERE id = ?2",
        params![lr, x],
    )
    .unwrap();
    expect_err(
        tx.execute(
            "UPDATE expense_receipt SET amount = 1 WHERE expense_id = ?1",
            [x],
        ),
        "receipts are locked",
    );
    expect_err(
        tx.execute(
            "INSERT INTO expense_receipt (expense_id, receipt_date, particulars, amount, created_at)
             VALUES (?1, '2026-11-19', 'Late one', 100, ?2)",
            params![x, NOW],
        ),
        "receipts are locked",
    );
    expect_err(
        tx.execute("DELETE FROM expense_receipt WHERE expense_id = ?1", [x]),
        "receipts are locked",
    );
}

#[test]
fn release_of_unsigned_or_unbalanced_dv_is_refused() {
    let (mut conn, o, _s) = db();
    let tx = conn.transaction().unwrap();
    open_books(&tx, &o);
    let (_res, x) = simple_expense(&tx, &o, "50", &[(o.mf, 1_000_00)]);
    // Fund shares that no longer match the DV lines. The database locks them
    // once the DV is issued; drop that lock to test the release's own check.
    tx.execute_batch("DROP TRIGGER expense_fund_share_locked_update")
        .unwrap();
    tx.execute(
        "UPDATE expense_fund_share SET amount = 900_00 WHERE expense_id = ?1",
        [x],
    )
    .unwrap();
    expect_err(
        postings::release_expense(&tx, x, "2026-09-03", NOW),
        "fund shares total 90000 but the DV lines total 100000",
    );

    let (_res, y) = simple_expense(&tx, &o, "51", &[(o.mf, 1_000_00)]);
    tx.execute("UPDATE expense SET dv_signed_on = NULL WHERE id = ?1", [y])
        .unwrap();
    expect_err(
        postings::release_expense(&tx, y, "2026-09-03", NOW),
        "must be signed",
    );
}

// --- Closing, reversals, shape ---------------------------------------------

#[test]
fn closing_into_the_wrong_fund_or_leaving_money_behind_is_refused() {
    let (mut conn, o, _s) = db();
    let tx = conn.transaction().unwrap();
    open_books(&tx, &o);
    let (sem2, prev_sem) = next_semester(&tx, &o);
    let mf2 = same_fund_in(&tx, o.mf, sem2);
    let balances = [
        (o.prev_admin, 100_000_00),
        (o.mf, 10_800_00),
        (o.sa, 73_800_00),
        (o.pp, 28_800_00),
    ];
    let close = |target: i64, skip: Option<i64>| {
        let mut e = NewEntry::new(o.sem, EntryKind::SemesterClose, "2026-12-18");
        let mut total = 0;
        for &(f, b) in &balances {
            if Some(f) == skip {
                continue;
            }
            total += b;
            e.lines.push(NewLine {
                fund_id: Some(f),
                amount: -b,
                ..Default::default()
            });
        }
        e.lines.push(NewLine {
            fund_id: Some(target),
            amount: total,
            ..Default::default()
        });
        e
    };
    let r = post_entry(&tx, &close(mf2, None), NOW);
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("previous_semester")),
        "{r:?}"
    );
    // Refused after writing (the check needs the balances): rolled back.
    let before = entry_count(&tx);
    let r = post_entry(&tx, &close(prev_sem, Some(o.sa)), NOW);
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("must end at zero")),
        "{r:?}"
    );
    assert_eq!(entry_count(&tx), before);
    assert_eq!(fund_balance(&tx, prev_sem), 0);
}

#[test]
fn reversal_must_mirror_the_original() {
    let (mut conn, o, s) = db();
    let tx = conn.transaction().unwrap();
    let en = enroll(&tx, &o, &s, "2024-1005", false);
    let entry = pay(
        &tx,
        &o,
        "6001",
        "2026-08-12",
        Pay::Enrollment {
            enrollment_id: en,
            amount: 650_00,
        },
    );
    // A caller-built mirror is refused outright, right or wrong: the
    // database writes reversal lines itself.
    let mut e = NewEntry::new(o.sem, EntryKind::Reversal, "2026-08-13");
    e.reverses_entry_id = Some(entry);
    e.reason = Some("wrong amount".into());
    e.recorded_by = Some("Alex Sample".into());
    e.payments.push(enrollment_payment(en, -650_00));
    e.lines.push(NewLine {
        fund_id: Some(o.sa),
        location_id: Some(o.cash),
        amount: -650_00,
        payment: Some(0),
        fee_part_id: None,
    });
    let r = post_entry(&tx, &e, NOW);
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("generated by the database")),
        "{r:?}"
    );
    assert_eq!(
        fund_balance(&tx, o.sa),
        205_00,
        "nothing of the refused entry remains"
    );

    // No reason, no reversal.
    let mut e = NewEntry::new(o.sem, EntryKind::Reversal, "2026-08-13");
    e.reverses_entry_id = Some(entry);
    e.recorded_by = Some("Alex Sample".into());
    e.reason = Some("  ".into());
    let r = post_entry(&tx, &e, NOW);
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("needs a reason")),
        "{r:?}"
    );
    expect_err(
        tx.execute(
            "INSERT INTO journal_entry (semester_id, kind, entry_date, reverses_entry_id, recorded_by, created_at)
             VALUES (?1, 'reversal', '2026-08-13', ?2, 'Alex Sample', ?3)",
            params![o.sem, entry, NOW],
        ),
        "CHECK constraint failed",
    );

    // Raw SQL: the database writes the mirror itself, and refuses anything
    // added to it.
    tx.execute(
        "INSERT INTO journal_entry (semester_id, kind, entry_date, reverses_entry_id, reason, recorded_by, created_at)
         VALUES (?1, 'reversal', '2026-08-13', ?2, 'typo', 'Alex Sample', ?3)",
        params![o.sem, entry, NOW],
    )
    .unwrap();
    let rev = tx.last_insert_rowid();
    let mirror: Vec<Line> = entry_lines(&tx, entry)
        .iter()
        .map(|l| (l.0, l.1, l.2, -l.3))
        .collect();
    assert_eq!(entry_lines(&tx, rev), mirror);
    assert_eq!(fund_balance(&tx, o.sa), 0);
    expect_err(
        tx.execute(
            "INSERT INTO journal_line (entry_id, fund_id, location_id, amount) VALUES (?1, ?2, ?3, 100)",
            params![rev, o.sa, o.cash],
        ),
        "nothing can be added",
    );
    expect_err(
        tx.execute(
            "INSERT INTO payment (entry_id, amount, enrollment_id) VALUES (?1, 100, ?2)",
            params![rev, en],
        ),
        "nothing can be added",
    );
    // A voiding payment anywhere else is refused.
    let orig_payment: i64 = tx
        .query_row("SELECT id FROM payment WHERE entry_id = ?1", [entry], |r| {
            r.get(0)
        })
        .unwrap();
    tx.execute(
        "INSERT INTO journal_entry (semester_id, kind, entry_date, created_at) VALUES (?1, 'income', '2026-08-14', ?2)",
        params![o.sem, NOW],
    )
    .unwrap();
    let other = tx.last_insert_rowid();
    expect_err(
        tx.execute(
            "INSERT INTO payment (entry_id, amount, enrollment_id, voids_payment_id) VALUES (?1, -65000, ?2, ?3)",
            params![other, en, orig_payment],
        ),
        "must mirror the payment it voids",
    );
}

#[test]
fn shape_checks_still_hold() {
    let (mut conn, o, s) = db();
    let tx = conn.transaction().unwrap();

    let mut e = NewEntry::new(o.sem, EntryKind::FundTransfer, "2026-08-12")
        .line(Some(o.income), None, 500_00)
        .line(Some(o.mf), None, -499_00);
    e.resolution_id = Some(resolution(&tx, o.ay, "9", "Transfer", "2026-08-11"));
    assert!(matches!(
        post_entry(&tx, &e, NOW),
        Err(LedgerError::Unbalanced { .. })
    ));

    let e = NewEntry::new(o.sem, EntryKind::OpeningBalance, "2026-08-12").line(None, None, 500_00);
    assert!(matches!(
        post_entry(&tx, &e, NOW),
        Err(LedgerError::LineWithoutFundOrLocation { .. })
    ));

    // A payment whose lines don't add up to it.
    let en = enroll(&tx, &o, &s, "2024-1006", false);
    let mut good = derive::enrollment_lines(&tx, en, 100_00, o.sem).unwrap();
    good.pop();
    let r = post_entry(
        &tx,
        &collection(&o, "2026-08-12", enrollment_payment(en, 100_00), &good),
        NOW,
    );
    assert!(
        matches!(r, Err(LedgerError::PaymentMismatch { .. })),
        "{r:?}"
    );

    // Payments only ride on income.
    let mut e = NewEntry::new(o.sem, EntryKind::OpeningBalance, "2026-08-12").line(
        Some(o.mf),
        Some(o.cash),
        100_00,
    );
    e.payments.push(enrollment_payment(en, 100_00));
    e.lines[0].payment = Some(0);
    let r = post_entry(&tx, &e, NOW);
    assert!(
        matches!(r, Err(LedgerError::Rule(ref m)) if m.contains("only income")),
        "{r:?}"
    );

    // A fund from the planned next semester is off limits to ordinary entries.
    let (sem2, _) = next_semester(&tx, &o);
    let e = NewEntry::new(o.sem, EntryKind::OpeningBalance, "2026-08-12").line(
        Some(same_fund_in(&tx, o.income, sem2)),
        Some(o.cash),
        1_00,
    );
    assert!(matches!(
        post_entry(&tx, &e, NOW),
        Err(LedgerError::FundOutsideSemester { .. })
    ));
}

// --- Triggers, with Rust bypassed ---------------------------------------------

#[test]
fn triggers_catch_raw_sql() {
    let (mut conn, o, _s) = db();
    let tx = conn.transaction().unwrap();
    open_books(&tx, &o);
    let first: i64 = tx
        .query_row("SELECT MIN(id) FROM journal_entry", [], |r| r.get(0))
        .unwrap();
    let new_entry = |kind: &str| {
        tx.execute(
            "INSERT INTO journal_entry (semester_id, kind, entry_date, created_at) VALUES (?1, ?2, '2026-09-01', ?3)",
            params![o.sem, kind, NOW],
        )
        .unwrap();
        tx.last_insert_rowid()
    };
    let raw_line = |entry: i64, fund: Option<i64>, loc: Option<i64>, amount: i64| {
        tx.execute(
            "INSERT INTO journal_line (entry_id, fund_id, location_id, amount) VALUES (?1, ?2, ?3, ?4)",
            params![entry, fund, loc, amount],
        )
    };

    // A second entry exists, so the opening entry can't gain lines.
    let e = new_entry("bank_adjustment");
    expect_err(
        raw_line(first, Some(o.mf), Some(o.bank), 1_00),
        "only be added to the entry being posted",
    );

    // Restricted money needs an authorizing resolution, even in raw SQL.
    expect_err(
        raw_line(e, Some(o.prev_admin), Some(o.bank), -1_00),
        "restricted fund",
    );

    // Funds from another semester.
    let (sem2, _) = next_semester(&tx, &o);
    let e = new_entry("bank_adjustment");
    expect_err(
        raw_line(e, Some(same_fund_in(&tx, o.mf, sem2)), Some(o.bank), 1_00),
        "fund belongs to another semester",
    );
}
