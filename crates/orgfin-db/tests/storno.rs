// SPDX-License-Identifier: GPL-3.0-or-later
//! Storno: reversing and correcting entries keyed wrong at the table.
//!
//! Members and amounts are invented.

// Amounts are written as pesos_centavos, e.g. 3_150_00 = PHP 3,150.00.
#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_db::ledger::{self, LedgerError};
use orgfin_db::postings::{self, Collection, FeeNote, Opening, Pay};
use rusqlite::{Connection, Transaction};

fn enroll(tx: &Transaction, o: &Org, s: &Schedule, student: &str, shirt: bool) -> (i64, i64) {
    let m = member(tx, student, "Sample", student);
    let optional: &[i64] = if shirt { &[s.shirt] } else { &[] };
    let en = postings::enroll_member(tx, o.sem, m, optional, None, None, "2026-08-12").unwrap();
    (m, en)
}

fn receipt<'a>(sem: i64, no: &'a str, date: &'a str, items: Vec<Pay>) -> Collection<'a> {
    Collection {
        semester_id: sem,
        date,
        receipt_no: no,
        payer_member_id: None,
        payer_name: "payer",
        received_by: Some("Bea Placeholder"),
        session_id: None,
        category_id: None,
        items,
    }
}

fn paid(conn: &Connection, en: i64) -> i64 {
    conn.query_row(
        "SELECT paid FROM enrollment_balance WHERE enrollment_id = ?1",
        [en],
        |r| r.get(0),
    )
    .unwrap()
}

/// (status, hidden_pair, reverses, reversed_by, replaces, replaced_by, reason, recorded_by)
type Audit = (
    String,
    bool,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

fn audit(conn: &Connection, entry: i64) -> Audit {
    conn.query_row(
        "SELECT status, hidden_pair, reverses_entry_id, reversed_by_entry_id, replaces_entry_id,
                replaced_by_entry_id, reason, recorded_by
           FROM journal_entry_audit WHERE entry_id = ?1",
        [entry],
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
            ))
        },
    )
    .unwrap()
}

#[test]
fn payment_keyed_as_100_instead_of_1000_is_corrected() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    let (_m, en) = enroll(&tx, &o, &s, "2024-2001", true);

    let wrong = postings::record_collection(
        &tx,
        &receipt(
            o.sem,
            "7001",
            "2026-08-12",
            vec![Pay::Enrollment {
                enrollment_id: en,
                amount: 100_00,
            }],
        ),
        NOW,
    )
    .unwrap();
    assert_eq!(paid(&tx, en), 100_00);

    let (rev, fixed) = postings::correct_collection(
        &tx,
        wrong,
        &receipt(
            o.sem,
            "7001",
            "2026-08-12",
            vec![Pay::Enrollment {
                enrollment_id: en,
                amount: 1_000_00,
            }],
        ),
        "keyed 100.00, receipt says 1,000.00",
        "Alex Sample",
        NOW,
    )
    .unwrap();

    // The reversal is the exact mirror of the original.
    let mirror: Vec<Line> = entry_lines(&tx, wrong)
        .iter()
        .map(|l| (l.0, l.1, l.2, -l.3))
        .collect();
    assert_eq!(entry_lines(&tx, rev), mirror);

    // Balances net the pair: as if 1,000.00 had been keyed right.
    assert_eq!(paid(&tx, en), 1_000_00);
    let left: i64 = tx
        .query_row(
            "SELECT COALESCE(SUM(part_amount - paid), 0) FROM enrollment_part_paid WHERE enrollment_id = ?1",
            [en],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 0, "every fee part exactly paid");
    assert_eq!(fund_balance(&tx, o.shirt), 350_00);
    assert_eq!(fund_balance(&tx, o.sa), 205_00);
    assert_eq!(location_balance(&tx, o.cash), 1_000_00);

    // The audit trail keeps all three, flagged and linked.
    assert_eq!(
        audit(&tx, wrong),
        (
            "reversed".into(),
            true,
            None,
            Some(rev),
            None,
            Some(fixed),
            None,
            None
        )
    );
    assert_eq!(
        audit(&tx, rev),
        (
            "reversal".into(),
            true,
            Some(wrong),
            None,
            None,
            None,
            Some("keyed 100.00, receipt says 1,000.00".into()),
            Some("Alex Sample".into())
        )
    );
    assert_eq!(
        audit(&tx, fixed),
        (
            "replacement".into(),
            false,
            None,
            None,
            Some(wrong),
            None,
            None,
            None
        )
    );

    // The voiding payment points at the payment it voids.
    let (voided, amount): (i64, i64) = tx
        .query_row(
            "SELECT v.voids_payment_id, v.amount FROM payment v WHERE v.entry_id = ?1",
            [rev],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let original: i64 = tx
        .query_row("SELECT id FROM payment WHERE entry_id = ?1", [wrong], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!((voided, amount), (original, -100_00));

    // Same paper receipt number, two records: the old one reversed, the new
    // one marked as its replacement.
    let receipts: Vec<(String, String)> = {
        let mut st = tx
            .prepare("SELECT receipt_no, status FROM collection_receipt_audit ORDER BY receipt_id")
            .unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(
        receipts,
        vec![
            ("7001".into(), "reversed".into()),
            ("7001".into(), "replacement".into())
        ]
    );

    // Neither the original nor the reversal can be reversed again.
    expect_err(
        postings::reverse_entry(&tx, wrong, "2026-08-13", "again", "Alex Sample", NOW),
        "already reversed",
    );
    expect_err(
        postings::reverse_entry(&tx, rev, "2026-08-13", "undo", "Alex Sample", NOW),
        "cannot itself be reversed",
    );
    assert_eq!(ledger::books_difference(&tx).unwrap(), 0);
}

#[test]
fn payment_for_the_wrong_member_is_moved() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    let (_a, en_a) = enroll(&tx, &o, &s, "2024-2002", false);
    let (_b, en_b) = enroll(&tx, &o, &s, "2024-2003", false);
    let wrong = postings::record_collection(
        &tx,
        &receipt(
            o.sem,
            "7002",
            "2026-08-12",
            vec![Pay::Enrollment {
                enrollment_id: en_a,
                amount: 650_00,
            }],
        ),
        NOW,
    )
    .unwrap();
    postings::correct_collection(
        &tx,
        wrong,
        &receipt(
            o.sem,
            "7002",
            "2026-08-12",
            vec![Pay::Enrollment {
                enrollment_id: en_b,
                amount: 650_00,
            }],
        ),
        "wrong member selected",
        "Alex Sample",
        NOW,
    )
    .unwrap();
    assert_eq!(paid(&tx, en_a), 0);
    assert_eq!(paid(&tx, en_b), 650_00);
    assert_eq!(fund_balance(&tx, o.mf), 30_00);
}

#[test]
fn reversing_a_note_payment_reopens_the_note() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    let (_m, en) = enroll(&tx, &o, &s, "2024-2004", false);
    postings::record_collection(
        &tx,
        &receipt(
            o.sem,
            "7003",
            "2026-08-12",
            vec![Pay::Enrollment {
                enrollment_id: en,
                amount: 300_00,
            }],
        ),
        NOW,
    )
    .unwrap();
    let note = postings::issue_fee_note(
        &tx,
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
    let e = postings::record_collection(
        &tx,
        &receipt(o.sem, "7004", "2026-09-01", vec![Pay::Note(note)]),
        NOW,
    )
    .unwrap();
    let status = |tx: &Transaction| -> String {
        tx.query_row(
            "SELECT status FROM promissory_note WHERE id = ?1",
            [note],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(status(&tx), "paid");
    postings::reverse_entry(
        &tx,
        e,
        "2026-09-02",
        "paid by another member's note",
        "Alex Sample",
        NOW,
    )
    .unwrap();
    assert_eq!(status(&tx), "open");
    assert_eq!(paid(&tx, en), 300_00);
    // Paid again, it routes from scratch.
    postings::record_collection(
        &tx,
        &receipt(o.sem, "7005", "2026-09-03", vec![Pay::Note(note)]),
        NOW,
    )
    .unwrap();
    assert_eq!(status(&tx), "paid");
}

#[test]
fn a_failed_correction_changes_nothing() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    let (_m, en) = enroll(&tx, &o, &s, "2024-2005", false);
    let e = postings::record_collection(
        &tx,
        &receipt(
            o.sem,
            "7006",
            "2026-08-12",
            vec![Pay::Enrollment {
                enrollment_id: en,
                amount: 100_00,
            }],
        ),
        NOW,
    )
    .unwrap();
    let before = entry_count(&tx);
    // The corrected amount is more than the member owes: the reposting fails,
    // so the reversal is undone too.
    expect_err(
        postings::correct_collection(
            &tx,
            e,
            &receipt(
                o.sem,
                "7006",
                "2026-08-12",
                vec![Pay::Enrollment {
                    enrollment_id: en,
                    amount: 700_00,
                }],
            ),
            "typo",
            "Alex Sample",
            NOW,
        ),
        "more than the 65000 still owed",
    );
    assert_eq!(entry_count(&tx), before);
    assert_eq!(audit(&tx, e).0, "active");
    assert_eq!(paid(&tx, en), 100_00);
}

#[test]
fn reversal_of_a_closed_semester_posts_in_the_open_one() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    let (_m, en) = enroll(&tx, &o, &s, "2024-2006", false);
    let e = postings::record_collection(
        &tx,
        &receipt(
            o.sem,
            "7007",
            "2026-08-12",
            vec![Pay::Enrollment {
                enrollment_id: en,
                amount: 300_00,
            }],
        ),
        NOW,
    )
    .unwrap();
    let (sem2, prev_sem) = next_semester(&tx, &o);
    postings::close_semester(&tx, o.sem, sem2, "2026-12-18", NOW).unwrap();
    assert_eq!(fund_balance(&tx, prev_sem), 300_00);

    let rev = postings::reverse_entry(
        &tx,
        e,
        "2027-01-15",
        "payment was never received",
        "Alex Sample",
        NOW,
    )
    .unwrap();
    let sem_of_rev: i64 = tx
        .query_row(
            "SELECT semester_id FROM journal_entry WHERE id = ?1",
            [rev],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(sem_of_rev, sem2);
    // Fund money comes back out of Funds from the Previous Semester; the fee
    // parts are kept, so the enrollment shows the full amount owed again.
    let lines = entry_lines(&tx, rev);
    assert!(lines
        .iter()
        .all(|l| l.0 == Some(prev_sem) && l.1 == Some(o.cash) && l.2.is_some() && l.3 < 0));
    assert_eq!(lines.iter().map(|l| l.3).sum::<i64>(), -300_00);
    assert_eq!(fund_balance(&tx, prev_sem), 0);
    assert_eq!(
        fund_balance(&tx, o.mf),
        0,
        "the closed semester's funds stay as closed"
    );
    assert_eq!(paid(&tx, en), 0);
    let left: i64 = tx
        .query_row(
            "SELECT SUM(part_amount - paid) FROM enrollment_part_paid WHERE enrollment_id = ?1",
            [en],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 650_00);
    // A prior-period correction is never hidden from the new semester's report.
    assert!(!audit(&tx, rev).1);
    assert!(!audit(&tx, e).1);
    assert_eq!(ledger::books_difference(&tx).unwrap(), 0);
}

#[test]
fn a_reversal_cannot_overdraw() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let tx = conn.transaction().unwrap();
    let opening = postings::opening_balance(
        &tx,
        o.sem,
        "2026-08-10",
        &[Opening {
            fund_id: o.mf,
            location_id: o.bank,
            amount: 1_000_00,
        }],
        NOW,
    )
    .unwrap();
    postings::transfer_cash(
        &tx,
        o.sem,
        o.bank,
        o.cash,
        1_000_00,
        "2026-08-11",
        None,
        NOW,
    )
    .unwrap();
    let r = postings::reverse_entry(&tx, opening, "2026-08-12", "wrong bank", "Alex Sample", NOW);
    assert!(
        matches!(r, Err(LedgerError::LocationShort { location_id, .. }) if location_id == o.bank),
        "{r:?}"
    );
    assert_eq!(
        audit(&tx, opening).0,
        "active",
        "nothing of the refused reversal remains"
    );
}

fn stage_and_dv(conn: &Connection, x: i64) -> (String, Option<String>) {
    conn.query_row(
        "SELECT s.stage, d.status FROM expense_status s JOIN expense x ON x.id = s.expense_id
           LEFT JOIN document d ON d.id = x.dv_document_id WHERE s.expense_id = ?1",
        [x],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .unwrap()
}

#[test]
fn dv_released_by_mistake_is_cancelled_and_replaced() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let tx = conn.transaction().unwrap();
    postings::opening_balance(
        &tx,
        o.sem,
        "2026-08-10",
        &[Opening {
            fund_id: o.mf,
            location_id: o.bank,
            amount: 5_000_00,
        }],
        NOW,
    )
    .unwrap();
    let (res, x) = simple_expense(&tx, &o, "30", &[(o.mf, 1_200_00)]);
    postings::withdraw_for_expense(&tx, x, o.bank, "2026-09-03", Some("WS-1"), NOW).unwrap();
    let release = postings::release_expense(&tx, x, "2026-09-04", NOW).unwrap();
    assert_eq!(fund_balance(&tx, o.mf), 3_800_00);

    // The cancel guard holds against a hand edit.
    expect_err(
        tx.execute(
            "UPDATE expense SET cancelled_on = '2026-09-05' WHERE id = ?1",
            [x],
        ),
        "after its release is reversed and its DV voided",
    );

    let reversals = postings::cancel_expense(
        &tx,
        x,
        "2026-09-05",
        "released to the wrong payee",
        "Alex Sample",
        NOW,
    )
    .unwrap();
    assert_eq!(reversals.len(), 1);
    assert_eq!(audit(&tx, release).0, "reversed");
    assert_eq!(
        stage_and_dv(&tx, x),
        ("cancelled".into(), Some("void".into()))
    );
    assert_eq!(fund_balance(&tx, o.mf), 5_000_00);
    assert_eq!(
        location_balance(&tx, o.cash),
        1_200_00,
        "the withdrawn cash is back on hand"
    );
    let released_on: Option<String> = tx
        .query_row("SELECT released_on FROM expense WHERE id = ?1", [x], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        released_on.as_deref(),
        Some("2026-09-04"),
        "milestones stay as they happened"
    );
    expect_err(
        postings::release_expense(&tx, x, "2026-09-06", NOW),
        "cancelled",
    );
    expect_err(
        tx.execute(
            "UPDATE expense SET payee_name = 'Someone' WHERE id = ?1",
            [x],
        ),
        "a cancelled expense cannot be changed",
    );

    // The replacement: same resolution, new DV, released once.
    let y = postings::replace_expense(&tx, x, NOW).unwrap();
    let (resolution, replaces): (i64, i64) = tx
        .query_row(
            "SELECT resolution_id, replaces_expense_id FROM expense WHERE id = ?1",
            [y],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((resolution, replaces), (res, x));
    sign_dv(&tx, y, "2026-09-06");
    postings::release_expense(&tx, y, "2026-09-07", NOW).unwrap();
    assert_eq!(fund_balance(&tx, o.mf), 3_800_00);
    assert_eq!(location_balance(&tx, o.cash), 0);

    // One live expense per resolution.
    expect_err(postings::replace_expense(&tx, x, NOW), "UNIQUE");
    assert_eq!(ledger::books_difference(&tx).unwrap(), 0);
}

#[test]
fn spent_money_is_liquidated_not_cancelled() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let tx = conn.transaction().unwrap();
    postings::opening_balance(
        &tx,
        o.sem,
        "2026-08-10",
        &[Opening {
            fund_id: o.mf,
            location_id: o.cash,
            amount: 5_000_00,
        }],
        NOW,
    )
    .unwrap();
    let (_res, x) = simple_expense(&tx, &o, "31", &[(o.mf, 1_000_00)]);
    postings::release_expense(&tx, x, "2026-09-04", NOW).unwrap();
    tx.execute(
        "INSERT INTO expense_receipt (expense_id, receipt_date, particulars, amount, created_at)
         VALUES (?1, '2026-09-05', 'Supplies', 40000, ?2)",
        rusqlite::params![x, NOW],
    )
    .unwrap();
    expect_err(
        postings::cancel_expense(&tx, x, "2026-09-06", "changed plans", "Alex Sample", NOW),
        "liquidate it instead",
    );
    assert_eq!(stage_and_dv(&tx, x).0, "released");
}

#[test]
fn a_redone_reimbursement_keeps_what_its_receipts_say() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let tx = conn.transaction().unwrap();
    let project: i64 = {
        tx.execute(
            "INSERT INTO project (semester_id, name, created_at) VALUES (?1, 'Sample', ?2)",
            rusqlite::params![o.sem, NOW],
        )
        .unwrap();
        tx.last_insert_rowid()
    };
    tx.execute(
        "INSERT INTO expense (project_id, kind, payee_name, purpose, created_at)
         VALUES (?1, 'reimbursement', 'Gio Sponsor', 'Supplies', ?2)",
        rusqlite::params![project, NOW],
    )
    .unwrap();
    let x = tx.last_insert_rowid();
    let mut budget = Vec::new();
    for (no, text) in [(1, "Paper"), (2, "Ink")] {
        tx.execute(
            "INSERT INTO expense_line (expense_id, line_no, particulars, amount) VALUES (?1, ?2, ?3, 10000)",
            rusqlite::params![x, no, text],
        )
        .unwrap();
        budget.push(tx.last_insert_rowid());
    }
    for (line, own) in [
        (Some(budget[1]), true),
        (Some(budget[0]), false),
        (None, false),
    ] {
        tx.execute(
            "INSERT INTO expense_receipt (expense_id, receipt_date, particulars, amount, expense_line_id, own_money, created_at)
             VALUES (?1, '2026-09-05', 'Supplies', 5000, ?2, ?3, ?4)",
            rusqlite::params![x, line, own, NOW],
        )
        .unwrap();
    }
    postings::cancel_expense(&tx, x, "2026-09-06", "wrong payee", "Alex Sample", NOW).unwrap();
    let y = postings::replace_expense(&tx, x, NOW).unwrap();
    let kept: Vec<(Option<String>, Option<i64>, bool)> = tx
        .prepare(
            "SELECT l.particulars, l.expense_id, r.own_money
               FROM expense_receipt r LEFT JOIN expense_line l ON l.id = r.expense_line_id
              WHERE r.expense_id = ?1 ORDER BY r.id",
        )
        .unwrap()
        .query_map([y], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        kept,
        [
            (Some("Ink".into()), Some(y), true),
            (Some("Paper".into()), Some(y), false),
            (None, None, false),
        ]
    );
}

#[test]
fn closing_a_semester_cannot_be_reversed() {
    for turnover in [false, true] {
        let mut conn = orgfin_db::open_in_memory().unwrap();
        let o = seed(&conn);
        let tx = conn.transaction().unwrap();
        let b = [Opening {
            fund_id: o.mf,
            location_id: o.bank,
            amount: 1_000_00,
        }];
        postings::opening_balance(&tx, o.sem, "2026-08-10", &b, NOW).unwrap();
        let (next, _) = next_semester(&tx, &o);
        let end = if turnover {
            tx.execute(
                "INSERT INTO fund (semester_id, code, name, role, restricted)
                 SELECT ?1, 'PREV_ADMIN', 'Funds from the Previous Administration', 'previous_administration', 1
                  WHERE NOT EXISTS (SELECT 1 FROM fund WHERE semester_id = ?1 AND role = 'previous_administration')",
                [next],
            )
            .unwrap();
            postings::turnover
        } else {
            postings::close_semester
        };
        let entry = end(&tx, o.sem, next, "2026-12-18", NOW).unwrap().unwrap();
        expect_err(
            postings::reverse_entry(&tx, entry, "2027-01-15", "too early", "Alex Sample", NOW),
            "the end of a semester cannot be reversed",
        );
    }
}
