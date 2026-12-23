// SPDX-License-Identifier: GPL-3.0-or-later
//! Pressure test: one Enrollment Mode session, through the intent API only.
//!
//! Fee schedule: see `common::schedule` (Department Fee 650.00 over five
//! funds, optional Department T-Shirt 350.00).
//!
//! Members (invented):
//!   A  fee only, pays 650.00 in full
//!   B  fee + shirt, pays 400.00 (the 40% minimum), PN for 600.00, pays on time
//!   C  fee only, pays 300.00, PN for 350.00, pays late
//!
//! The crate computes every split; the test checks the lines it wrote against
//! an independent copy of the pro rata rule (`common::pro_rata`).

// Amounts are written as pesos_centavos, e.g. 4_920_00 = PHP 4,920.00.
#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_db::ledger;
use orgfin_db::postings::{self, Collection, FeeNote, Pay};
use rusqlite::{params, Connection, Transaction};

fn enroll(
    tx: &Transaction,
    o: &Org,
    s: &Schedule,
    session: Option<i64>,
    member: i64,
    with_shirt: bool,
) -> i64 {
    let optional: &[i64] = if with_shirt { &[s.shirt] } else { &[] };
    postings::enroll_member(
        tx,
        o.sem,
        member,
        optional,
        session,
        Some("2"),
        Some("Networks"),
        "2026-08-12",
    )
    .unwrap()
}

fn collect(
    tx: &Transaction,
    o: &Org,
    category: i64,
    receipt_no: &str,
    date: &str,
    item: Pay,
) -> i64 {
    postings::record_collection(
        tx,
        &Collection {
            semester_id: o.sem,
            date,
            receipt_no,
            payer_member_id: None,
            payer_name: "payer",
            received_by: Some("Alex Sample"),
            session_id: None,
            category_id: Some(category),
            items: vec![item],
        },
        NOW,
    )
    .unwrap()
}

fn note(enrollment_id: i64) -> FeeNote<'static> {
    FeeNote {
        enrollment_id,
        issued_on: "2026-08-12",
        due_on: None,
        reason: "pending_disbursement",
        explanation: Some("Scholarship stipend not yet released"),
        documents_verified: true,
        approved_by: "Alex Sample",
    }
}

/// Parts of a member's whole charge as (part, fund, amount).
fn charge_parts(s: &Schedule, with_shirt: bool) -> Vec<(i64, i64, i64)> {
    let mut parts = s.fee_parts.clone();
    if with_shirt {
        parts.push(s.shirt_part);
    }
    parts
}

/// Expected lines for paying `amount` pro rata over `parts`, from the
/// independent oracle.
fn oracle(o: &Org, amount: i64, parts: &[(i64, i64, i64)]) -> Vec<Line> {
    let weights: Vec<i64> = parts.iter().map(|p| p.2).collect();
    pro_rata(amount, &weights)
        .into_iter()
        .zip(parts)
        .filter(|(share, _)| *share != 0)
        .map(|(share, p)| (Some(p.1), Some(o.cash), Some(p.0), share))
        .collect()
}

fn amounts(lines: &[Line]) -> Vec<i64> {
    lines.iter().map(|l| l.3).collect()
}

/// Still owed on each part, as (part, fund, outstanding).
fn outstanding(conn: &Connection, en: i64) -> Vec<(i64, i64, i64)> {
    let mut s = conn
        .prepare(
            "SELECT fee_part_id, fund_id, part_amount - paid FROM enrollment_part_paid
              WHERE enrollment_id = ?1 AND part_amount - paid <> 0 ORDER BY fee_part_id",
        )
        .unwrap();
    s.query_map([en], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn note_status(conn: &Connection, id: i64) -> String {
    conn.query_row(
        "SELECT status FROM promissory_note WHERE id = ?1",
        [id],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn enrollment_session_pro_rata_and_promissory_notes() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);

    let tx = conn.transaction().unwrap();
    tx.execute(
        "INSERT INTO enrollment_session (semester_id, opened_at, first_receipt_no, opening_cash)
         VALUES (?1, '2026-08-12T08:00:00Z', '1001', 0)",
        [o.sem],
    )
    .unwrap();
    let session = tx.last_insert_rowid();

    // A: full payment.
    let a = member(&tx, "2024-0001", "Alpha", "Ana");
    let en_a = enroll(&tx, &o, &s, Some(session), a, false);
    let e = collect(
        &tx,
        &o,
        s.category_enroll,
        "1001",
        "2026-08-12",
        Pay::Enrollment {
            enrollment_id: en_a,
            amount: 650_00,
        },
    );
    let lines = entry_lines(&tx, e);
    assert_eq!(lines, oracle(&o, 650_00, &charge_parts(&s, false)));
    assert_eq!(amounts(&lines), vec![25_00, 75_00, 215_00, 200_00, 135_00]);
    // Paying more than is owed is refused.
    expect_err(
        postings::record_collection(
            &tx,
            &Collection {
                semester_id: o.sem,
                date: "2026-08-12",
                receipt_no: "1001-X",
                payer_member_id: Some(a),
                payer_name: "Ana Alpha",
                received_by: None,
                session_id: Some(session),
                category_id: None,
                items: vec![Pay::Enrollment {
                    enrollment_id: en_a,
                    amount: 1_00,
                }],
            },
            NOW,
        ),
        "more than the 0 still owed",
    );

    // B: fee + shirt = 1,000.00. No note before the 40% minimum is paid.
    let b = member(&tx, "2024-0002", "Bravo", "Ben");
    let en_b = enroll(&tx, &o, &s, Some(session), b, true);
    expect_err(
        postings::issue_fee_note(&tx, &note(en_b), NOW),
        "must pay at least 40000",
    );
    let e = collect(
        &tx,
        &o,
        s.category_enroll,
        "1002",
        "2026-08-12",
        Pay::Enrollment {
            enrollment_id: en_b,
            amount: 400_00,
        },
    );
    let lines = entry_lines(&tx, e);
    assert_eq!(lines, oracle(&o, 400_00, &charge_parts(&s, true)));
    assert_eq!(
        amounts(&lines),
        vec![10_00, 30_00, 86_00, 80_00, 54_00, 140_00]
    );
    let pn_b = postings::issue_fee_note(&tx, &note(en_b), NOW).unwrap();
    let (amount, due): (i64, String) = tx
        .query_row(
            "SELECT amount, due_on FROM promissory_note WHERE id = ?1",
            [pn_b],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        (amount, due.as_str()),
        (600_00, "2026-09-12"),
        "note = balance, due one month later"
    );

    // C: pays 300.00 of 650.00. The split does not divide evenly: the last
    // part takes the leftover centavo (62.30, where rounding alone gives 62.31).
    let c = member(&tx, "2024-0003", "Charlie", "Cy");
    let en_c = enroll(&tx, &o, &s, Some(session), c, false);
    let e = collect(
        &tx,
        &o,
        s.category_enroll,
        "1003",
        "2026-08-12",
        Pay::Enrollment {
            enrollment_id: en_c,
            amount: 300_00,
        },
    );
    let lines = entry_lines(&tx, e);
    assert_eq!(lines, oracle(&o, 300_00, &charge_parts(&s, false)));
    assert_eq!(amounts(&lines), vec![11_54, 34_62, 99_23, 92_31, 62_30]);
    let pn_c = postings::issue_fee_note(&tx, &note(en_c), NOW).unwrap();

    // A note cannot be marked paid by hand; only payments do that.
    expect_err(
        tx.execute(
            "UPDATE promissory_note SET status = 'paid' WHERE id = ?1",
            [pn_c],
        ),
        "must match its payments",
    );
    // C cannot hold a second fee note while one is open.
    expect_err(
        postings::issue_fee_note(&tx, &note(en_c), NOW),
        "settle that first",
    );

    tx.execute(
        "UPDATE enrollment_session SET closed_at = '2026-08-12T17:00:00Z', counted_cash = 135000 WHERE id = ?1",
        [session],
    )
    .unwrap();
    tx.commit().unwrap();

    // Session close: expected cash = counted, so no over/short.
    assert_eq!(location_balance(&conn, o.cash), 1_350_00);
    // Cash basis: B's and C's promised money is in no fund yet.
    assert_eq!(fund_balance(&conn, o.mf), 25_00 + 10_00 + 11_54);
    assert_eq!(fund_balance(&conn, o.shirt), 140_00);

    // B pays on time: the payment settles each part's exact remainder.
    let tx = conn.transaction().unwrap();
    let rest = outstanding(&tx, en_b);
    assert_eq!(
        rest.iter().map(|p| p.2).collect::<Vec<_>>(),
        vec![15_00, 45_00, 129_00, 120_00, 81_00, 210_00]
    );
    let e = collect(
        &tx,
        &o,
        s.category_pn,
        "1004",
        "2026-09-01",
        Pay::Note(pn_b),
    );
    assert_eq!(
        entry_lines(&tx, e),
        rest.iter()
            .map(|p| (Some(p.1), Some(o.cash), Some(p.0), p.2))
            .collect::<Vec<_>>()
    );
    assert_eq!(note_status(&tx, pn_b), "paid");
    // A paid note cannot be paid again.
    expect_err(
        postings::record_collection(
            &tx,
            &Collection {
                semester_id: o.sem,
                date: "2026-09-02",
                receipt_no: "1004-X",
                payer_member_id: Some(b),
                payer_name: "Ben Bravo",
                received_by: None,
                session_id: None,
                category_id: None,
                items: vec![Pay::Note(pn_b)],
            },
            NOW,
        ),
        "is paid, not open",
    );

    // C pays after the due date: everything goes to the Overdue fund.
    let e = collect(
        &tx,
        &o,
        s.category_pn,
        "1005",
        "2026-10-02",
        Pay::Note(pn_c),
    );
    assert_eq!(
        entry_lines(&tx, e),
        vec![(Some(o.overdue), Some(o.cash), None, 350_00)]
    );
    assert_eq!(note_status(&tx, pn_c), "paid");
    tx.commit().unwrap();

    // Every enrollment is settled.
    let rows: Vec<(i64, i64, i64)> = {
        let mut stmt = conn
            .prepare("SELECT enrollment_id, charged, paid FROM enrollment_balance ORDER BY enrollment_id")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(
        rows,
        vec![
            (en_a, 650_00, 650_00),
            (en_b, 1_000_00, 1_000_00),
            (en_c, 650_00, 650_00)
        ]
    );

    // B's parts are paid exactly; C's parts keep only the on-time 300.00.
    assert!(outstanding(&conn, en_b).is_empty());
    assert_eq!(
        outstanding(&conn, en_c).iter().map(|p| p.2).sum::<i64>(),
        350_00
    );

    // Funds: MF got A 25.00 + B 10.00 + 15.00 + C 11.54.
    assert_eq!(fund_balance(&conn, o.mf), 61_54);
    assert_eq!(fund_balance(&conn, o.shirt), 350_00);
    assert_eq!(fund_balance(&conn, o.overdue), 350_00);
    assert_eq!(location_balance(&conn, o.cash), 2_300_00);
    assert_eq!(ledger::books_difference(&conn).unwrap(), 0);
}

#[test]
fn fines_other_income_and_reversal() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    let m = member(&tx, "2024-0011", "Foxtrot", "Fay");
    let en = enroll(&tx, &o, &s, None, m, true);

    tx.execute(
        "INSERT INTO fine_event (semester_id, name, held_on) VALUES (?1, 'General Assembly', '2026-09-20')",
        [o.sem],
    )
    .unwrap();
    let ev = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO fine (fine_event_id, member_id, missed_sign_in, missed_sign_out) VALUES (?1, ?2, 1, 0)",
        params![ev, m],
    )
    .unwrap();
    let fine = tx.last_insert_rowid();

    // One receipt pays part of the fee and the fine: two payments, each routed
    // by its own rule.
    let e = postings::record_collection(
        &tx,
        &Collection {
            semester_id: o.sem,
            date: "2026-09-21",
            receipt_no: "2001",
            payer_member_id: Some(m),
            payer_name: "Fay Foxtrot",
            received_by: None,
            session_id: None,
            category_id: None,
            items: vec![
                Pay::Enrollment {
                    enrollment_id: en,
                    amount: 1_000_00,
                },
                Pay::Fine(fine),
            ],
        },
        NOW,
    )
    .unwrap();
    let mut want = oracle(&o, 1_000_00, &charge_parts(&s, true));
    want.push((Some(o.fines), Some(o.cash), None, 50_00));
    assert_eq!(entry_lines(&tx, e), want);
    assert_eq!(fund_balance(&tx, o.fines), 50_00);

    // IGP income follows the category's rule (100% Income Fund).
    let igp = postings::record_other_income(
        &tx,
        o.sem,
        s.category_igp,
        o.cash,
        1_234_56,
        "2026-09-22",
        Some("AR-1"),
        NOW,
    )
    .unwrap();
    assert_eq!(
        entry_lines(&tx, igp),
        vec![(Some(o.income), Some(o.cash), None, 1_234_56)]
    );
    // An enrollment category cannot be used as a lump sum.
    expect_err(
        postings::record_other_income(
            &tx,
            o.sem,
            s.category_enroll,
            o.cash,
            1_00,
            "2026-09-22",
            None,
            NOW,
        ),
        "not as a lump sum",
    );

    // Reversing the collection mirrors lines and payments; the fine and the
    // enrollment are owed again.
    let r =
        postings::reverse_entry(&tx, e, "2026-09-23", "wrong member", "Alex Sample", NOW).unwrap();
    assert_eq!(
        entry_lines(&tx, r),
        want.iter()
            .map(|l| (l.0, l.1, l.2, -l.3))
            .collect::<Vec<_>>()
    );
    assert_eq!(fund_balance(&tx, o.fines), 0);
    let paid: i64 = tx
        .query_row(
            "SELECT paid FROM enrollment_balance WHERE enrollment_id = ?1",
            [en],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(paid, 0);
    expect_err(
        postings::reverse_entry(&tx, r, "2026-09-24", "undo", "Alex Sample", NOW),
        "cannot itself be reversed",
    );
    expect_err(
        postings::reverse_entry(&tx, e, "2026-09-24", "again", "Alex Sample", NOW),
        "already reversed",
    );
    assert_eq!(ledger::books_difference(&tx).unwrap(), 0);
}

#[test]
fn balance_paid_after_semester_close_lands_in_the_new_semester() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    let m = member(&tx, "2024-0012", "Golf", "Gil");
    let en = enroll(&tx, &o, &s, None, m, false);
    collect(
        &tx,
        &o,
        s.category_enroll,
        "3001",
        "2026-08-12",
        Pay::Enrollment {
            enrollment_id: en,
            amount: 300_00,
        },
    );
    let (sem2, prev_sem) = next_semester(&tx, &o);
    postings::close_semester(&tx, o.sem, sem2, "2026-12-18", NOW).unwrap();
    assert_eq!(fund_balance(&tx, prev_sem), 300_00);

    // The remaining 350.00 is split over each part's exact remainder, into
    // the new semester's funds made from the same templates.
    let rest = outstanding(&tx, en);
    let e = postings::record_collection(
        &tx,
        &Collection {
            semester_id: sem2,
            date: "2027-01-15",
            receipt_no: "3002",
            payer_member_id: Some(m),
            payer_name: "Gil Golf",
            received_by: None,
            session_id: None,
            category_id: None,
            items: vec![Pay::Enrollment {
                enrollment_id: en,
                amount: 350_00,
            }],
        },
        NOW,
    )
    .unwrap();
    assert_eq!(
        entry_lines(&tx, e),
        rest.iter()
            .map(|p| (
                Some(same_fund_in(&tx, p.1, sem2)),
                Some(o.cash),
                Some(p.0),
                p.2
            ))
            .collect::<Vec<_>>()
    );
    assert!(
        outstanding(&tx, en).is_empty(),
        "the parts know they are paid"
    );
    assert_eq!(ledger::books_difference(&tx).unwrap(), 0);
}

#[test]
fn derived_values_and_guarded_copies() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();

    // Collectors are rows, one per officer at the table.
    tx.execute(
        "INSERT INTO enrollment_session (semester_id, opened_at, opening_cash) VALUES (?1, '2026-08-12T08:00:00Z', 0)",
        [o.sem],
    )
    .unwrap();
    let session = tx.last_insert_rowid();
    for (pos, name) in [(1, "Alex Sample"), (2, "Bea Placeholder")] {
        tx.execute(
            "INSERT INTO enrollment_session_collector (session_id, position, name) VALUES (?1, ?2, ?3)",
            params![session, pos, name],
        )
        .unwrap();
    }

    // Receipt serial is derived from the receipt number.
    let m = member(&tx, "2024-0009", "Delta", "Dee");
    let en = enroll(&tx, &o, &s, Some(session), m, false);
    collect(
        &tx,
        &o,
        s.category_enroll,
        "001207",
        "2026-08-12",
        Pay::Enrollment {
            enrollment_id: en,
            amount: 650_00,
        },
    );
    let serial: Option<i64> = tx
        .query_row(
            "SELECT serial FROM collection_receipt WHERE receipt_no = '001207'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(serial, Some(1207));

    // The fee schedule is locked once a member is charged.
    expect_err(
        tx.execute(
            "UPDATE fee_part SET amount = 30_00 WHERE id = ?1",
            [s.fee_parts[0].0],
        ),
        "fee schedule is in use and locked",
    );
    expect_err(
        tx.execute(
            "INSERT INTO fee_part (fee_item_id, fund_id, amount) VALUES (?1, ?2, 1000)",
            params![s.fee, o.income],
        ),
        "fee schedule is in use and locked",
    );
    expect_err(
        tx.execute(
            "UPDATE enrollment_charge SET amount = 1 WHERE enrollment_id = ?1",
            [en],
        ),
        "an enrollment charge cannot be changed",
    );
    expect_err(
        tx.execute(
            "DELETE FROM enrollment_charge WHERE enrollment_id = ?1",
            [en],
        ),
        "cannot be removed once payments exist",
    );
    // A charge must equal the item total.
    let m2 = member(&tx, "2024-0013", "Hotel", "Hal");
    tx.execute(
        "INSERT INTO enrollment (semester_id, member_id, enrolled_on) VALUES (?1, ?2, '2026-08-12')",
        params![o.sem, m2],
    )
    .unwrap();
    let en2 = tx.last_insert_rowid();
    expect_err(
        tx.execute(
            "INSERT INTO enrollment_charge VALUES (?1, ?2, 60000)",
            params![en2, s.fee],
        ),
        "charge amount must equal the fee item total",
    );

    // A fee note must name the enrollment's own member.
    let other = member(&tx, "2024-0010", "Echo", "Em");
    expect_err(
        tx.execute(
            "INSERT INTO promissory_note (member_id, semester_id, kind, enrollment_id, amount, issued_on, due_on,
                                          reason, created_at)
             VALUES (?1, ?2, 'fee', ?3, 100, '2026-08-12', '2026-09-12', 'hardship', ?4)",
            params![other, o.sem, en, NOW],
        ),
        "differs from its enrollment",
    );

    // Fine amounts are derived; the rate locks once fines exist.
    tx.execute(
        "INSERT INTO fine_event (semester_id, name, held_on) VALUES (?1, 'General Assembly', '2026-09-20')",
        [o.sem],
    )
    .unwrap();
    let ev = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO fine (fine_event_id, member_id, missed_sign_in, missed_sign_out) VALUES (?1, ?2, 1, 1)",
        params![ev, m],
    )
    .unwrap();
    let due: i64 = tx
        .query_row(
            "SELECT amount FROM fine_due WHERE member_id = ?1",
            [m],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(due, 100_00);
    expect_err(
        tx.execute(
            "UPDATE fine_event SET rate_per_miss = 10000 WHERE id = ?1",
            [ev],
        ),
        "rate is locked",
    );
}

#[test]
fn promissory_note_cap_uses_expected_headcount() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    let tx = conn.transaction().unwrap();
    // floor(398 x 10%) = 39; lower the headcount to make the cap 1.
    tx.execute(
        "UPDATE semester SET expected_members = 19 WHERE id = ?1",
        [o.sem],
    )
    .unwrap();
    let mut notes = Vec::new();
    for i in 0..2 {
        let m = member(&tx, &format!("2024-01{i:02}"), "India", "Ivy");
        let en = enroll(&tx, &o, &s, None, m, false);
        collect(
            &tx,
            &o,
            s.category_enroll,
            &format!("40{i:02}"),
            "2026-08-12",
            Pay::Enrollment {
                enrollment_id: en,
                amount: 260_00,
            },
        );
        notes.push(postings::issue_fee_note(&tx, &note(en), NOW));
    }
    assert!(notes[0].is_ok());
    expect_err(notes.pop().unwrap(), "cap for this semester (1) is reached");
}
