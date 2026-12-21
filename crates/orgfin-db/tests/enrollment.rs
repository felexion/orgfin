// SPDX-License-Identifier: GPL-3.0-or-later
//! Pressure test: one Enrollment Mode session.
//!
//! Fee schedule (only SA 215, MF 25 and P&P 75 are from the real JITS
//! schedule; the other two parts are illustrative):
//!   Department Fee 650.00 = MF 25 + P&P 75 + SA 215 + STD 200 + MISC 135
//!   Department T-Shirt 350.00 (optional) = SHIRT 350
//!
//! Members (invented):
//!   A  fee only, pays 650.00 in full
//!   B  fee + shirt, pays 400.00 (the 40% minimum), PN for 600.00, pays on time
//!   C  fee only, pays 300.00, PN for 350.00, pays late

// Amounts are written as pesos_centavos, e.g. 4_920_00 = PHP 4,920.00.
#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_db::ledger::{self, EntryKind, LedgerError, NewEntry, NewLine, NewPayment};
use rusqlite::{params, Connection, Transaction};

struct Schedule {
    fee: i64,
    shirt: i64,
    /// (fee_part_id, fund_id, amount) for the fee, then the shirt part.
    fee_parts: Vec<(i64, i64, i64)>,
    shirt_part: (i64, i64, i64),
    category_enroll: i64,
    category_pn: i64,
}

fn schedule(conn: &Connection, o: &Org) -> Schedule {
    conn.execute(
        "INSERT INTO fee_item (semester_id, name, optional, sort_order) VALUES (?1, 'Department Fee', 0, 1)",
        [o.sem],
    )
    .unwrap();
    let fee = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO fee_item (semester_id, name, optional, sort_order) VALUES (?1, 'Department T-Shirt', 1, 2)",
        [o.sem],
    )
    .unwrap();
    let shirt = conn.last_insert_rowid();
    let part = |item: i64, fund: i64, amount: i64, order: i64| {
        conn.execute(
            "INSERT INTO fee_part (fee_item_id, fund_id, amount, sort_order) VALUES (?1, ?2, ?3, ?4)",
            params![item, fund, amount, order],
        )
        .unwrap();
        (conn.last_insert_rowid(), fund, amount)
    };
    let fee_parts = vec![
        part(fee, o.mf, 25_00, 1),
        part(fee, o.pp, 75_00, 2),
        part(fee, o.sa, 215_00, 3),
        part(fee, o.std, 200_00, 4),
        part(fee, o.misc, 135_00, 5),
    ];
    let shirt_part = part(shirt, o.shirt, 350_00, 1);
    conn.execute(
        "INSERT INTO fee_activity (fee_part_id, name, rate) VALUES (?1, 'Acquaintance Party', 15000)",
        [fee_parts[2].0],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO fee_activity (fee_part_id, name, rate) VALUES (?1, 'Designer''s fee', 2000)",
        [shirt_part.0],
    )
    .unwrap();
    conn.execute_batch(
        "INSERT INTO income_category (code, name, kind) VALUES ('DEPT_FEES', 'Department Fees', 'enrollment');
         INSERT INTO income_category (code, name, kind) VALUES ('RECEIVABLES', 'Receivables / Promissory Collections', 'promissory');",
    )
    .unwrap();
    let category_enroll: i64 = conn
        .query_row(
            "SELECT id FROM income_category WHERE code = 'DEPT_FEES'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let category_pn: i64 = conn
        .query_row(
            "SELECT id FROM income_category WHERE code = 'RECEIVABLES'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    Schedule {
        fee,
        shirt,
        fee_parts,
        shirt_part,
        category_enroll,
        category_pn,
    }
}

fn member(tx: &Transaction, student_id: &str, last: &str, first: &str) -> i64 {
    tx.execute(
        "INSERT INTO member (student_id, last_name, first_name, year_level, track, created_at)
         VALUES (?1, ?2, ?3, '2', 'Networks', ?4)",
        params![student_id, last, first, NOW],
    )
    .unwrap();
    tx.last_insert_rowid()
}

fn enroll(
    tx: &Transaction,
    o: &Org,
    s: &Schedule,
    session: i64,
    member: i64,
    with_shirt: bool,
) -> i64 {
    tx.execute(
        "INSERT INTO enrollment (semester_id, member_id, year_level, track, enrolled_on, session_id)
         VALUES (?1, ?2, '2', 'Networks', '2026-08-12', ?3)",
        params![o.sem, member, session],
    )
    .unwrap();
    let en = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO enrollment_charge VALUES (?1, ?2, 65000)",
        params![en, s.fee],
    )
    .unwrap();
    if with_shirt {
        tx.execute(
            "INSERT INTO enrollment_charge VALUES (?1, ?2, 35000)",
            params![en, s.shirt],
        )
        .unwrap();
    }
    en
}

/// Parts of a member's whole enrollment charge (fee, plus shirt if taken).
fn charge_parts(s: &Schedule, with_shirt: bool) -> Vec<(i64, i64, i64)> {
    let mut parts = s.fee_parts.clone();
    if with_shirt {
        parts.push(s.shirt_part);
    }
    parts
}

/// A collection on a booklet receipt, with lines given per fee part.
fn collect(
    tx: &Transaction,
    o: &Org,
    category: i64,
    receipt_no: &str,
    date: &str,
    payment: NewPayment,
    lines: Vec<(i64, Option<i64>, i64)>, // (fund, fee_part, amount)
) -> i64 {
    let mut e = NewEntry::new(o.sem, EntryKind::Income, date);
    e.income_category_id = Some(category);
    e.reference = Some(receipt_no.into());
    e.payments.push(payment);
    for (fund, part, amount) in lines {
        e.lines.push(NewLine {
            fund_id: Some(fund),
            location_id: Some(o.cash),
            amount,
            payment: Some(0),
            fee_part_id: part,
        });
    }
    let entry = ledger::post_entry(tx, &e, NOW).unwrap();
    tx.execute(
        "INSERT INTO collection_receipt (semester_id, receipt_no, receipt_date, payer_name, entry_id, created_at)
         VALUES (?1, ?2, ?3, 'payer', ?4, ?5)",
        params![o.sem, receipt_no, date, entry, NOW],
    )
    .unwrap();
    entry
}

fn pro_rata_lines(amount: i64, parts: &[(i64, i64, i64)]) -> Vec<(i64, Option<i64>, i64)> {
    let amounts: Vec<i64> = parts.iter().map(|p| p.2).collect();
    pro_rata(amount, &amounts)
        .into_iter()
        .zip(parts)
        .filter(|(share, _)| *share != 0)
        .map(|(share, p)| (p.1, Some(p.0), share))
        .collect()
}

/// What is still owed on each part, exactly (charge part minus paid to part).
fn outstanding_lines(conn: &Connection, en: i64) -> Vec<(i64, Option<i64>, i64)> {
    let mut s = conn
        .prepare(
            "SELECT fund_id, fee_part_id, part_amount - paid FROM enrollment_part_paid
              WHERE enrollment_id = ?1 AND part_amount - paid <> 0 ORDER BY fee_part_id",
        )
        .unwrap();
    s.query_map([en], |r| Ok((r.get(0)?, Some(r.get(1)?), r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn issue_pn(
    tx: &Transaction,
    o: &Org,
    member: i64,
    en: i64,
    amount: i64,
    due_on: &str,
) -> rusqlite::Result<i64> {
    tx.execute(
        "INSERT INTO promissory_note (member_id, semester_id, kind, enrollment_id, amount, issued_on, due_on,
                                      reason, explanation, documents_verified, approved_by, created_at)
         VALUES (?1, ?2, 'fee', ?3, ?4, '2026-08-12', ?5, 'pending_disbursement',
                 'Scholarship stipend not yet released', 1, 'Alex Sample', ?6)",
        params![member, o.sem, en, amount, due_on, NOW],
    )?;
    Ok(tx.last_insert_rowid())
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

    // PN cap from the semester's expected headcount: floor(398 x 10%) = 39.
    let cap: i64 = tx
        .query_row(
            "SELECT expected_members * pn_cap_bp / 10000 FROM semester WHERE id = ?1",
            [o.sem],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cap, 39);

    // A: full payment.
    let a = member(&tx, "2024-0001", "Alpha", "Ana");
    let en_a = enroll(&tx, &o, &s, session, a, false);
    let lines = pro_rata_lines(650_00, &charge_parts(&s, false));
    assert_eq!(
        lines.iter().map(|l| l.2).collect::<Vec<_>>(),
        vec![25_00, 75_00, 215_00, 200_00, 135_00]
    );
    collect(
        &tx,
        &o,
        s.category_enroll,
        "1001",
        "2026-08-12",
        NewPayment {
            amount: 650_00,
            enrollment_id: Some(en_a),
            ..Default::default()
        },
        lines,
    );

    // B: fee + shirt = 1,000.00; pays the 40% minimum.
    let b = member(&tx, "2024-0002", "Bravo", "Ben");
    let en_b = enroll(&tx, &o, &s, session, b, true);
    let min_b: i64 = tx
        .query_row(
            "SELECT (SELECT SUM(amount) FROM enrollment_charge WHERE enrollment_id = ?1) * pn_min_payment_bp / 10000
               FROM semester WHERE id = ?2",
            params![en_b, o.sem],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(min_b, 400_00);
    let lines = pro_rata_lines(400_00, &charge_parts(&s, true));
    assert_eq!(
        lines.iter().map(|l| l.2).collect::<Vec<_>>(),
        vec![10_00, 30_00, 86_00, 80_00, 54_00, 140_00]
    );
    collect(
        &tx,
        &o,
        s.category_enroll,
        "1002",
        "2026-08-12",
        NewPayment {
            amount: 400_00,
            enrollment_id: Some(en_b),
            ..Default::default()
        },
        lines,
    );
    let pn_b = issue_pn(&tx, &o, b, en_b, 600_00, "2026-09-12").unwrap();

    // C: pays 300.00 of 650.00. The split does not divide evenly: the last
    // part takes the leftover centavo (62.30, where rounding alone gives 62.31).
    let c = member(&tx, "2024-0003", "Charlie", "Cy");
    let en_c = enroll(&tx, &o, &s, session, c, false);
    let lines = pro_rata_lines(300_00, &charge_parts(&s, false));
    assert_eq!(
        lines.iter().map(|l| l.2).collect::<Vec<_>>(),
        vec![11_54, 34_62, 99_23, 92_31, 62_30]
    );
    assert_eq!(lines.iter().map(|l| l.2).sum::<i64>(), 300_00);
    collect(
        &tx,
        &o,
        s.category_enroll,
        "1003",
        "2026-08-12",
        NewPayment {
            amount: 300_00,
            enrollment_id: Some(en_c),
            ..Default::default()
        },
        lines,
    );
    let pn_c = issue_pn(&tx, &o, c, en_c, 350_00, "2026-09-12").unwrap();

    // A note cannot be marked paid by hand; only payments do that.
    expect_err(
        tx.execute(
            "UPDATE promissory_note SET status = 'paid' WHERE id = ?1",
            [pn_c],
        ),
        "must match its payments",
    );

    // C cannot hold a second fee note while one is open.
    assert!(issue_pn(&tx, &o, c, en_c, 1_00, "2026-09-12").is_err());

    // A payment whose lines don't add up to it is refused.
    let mut bad = NewEntry::new(o.sem, EntryKind::Income, "2026-08-12");
    bad.payments.push(NewPayment {
        amount: 100_00,
        enrollment_id: Some(en_a),
        ..Default::default()
    });
    bad.lines.push(NewLine {
        fund_id: Some(o.mf),
        location_id: Some(o.cash),
        amount: 99_99,
        payment: Some(0),
        fee_part_id: None,
    });
    assert!(matches!(
        ledger::post_entry(&tx, &bad, NOW),
        Err(LedgerError::PaymentMismatch { .. })
    ));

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
    let lines = outstanding_lines(&tx, en_b);
    assert_eq!(
        lines.iter().map(|l| l.2).collect::<Vec<_>>(),
        vec![15_00, 45_00, 129_00, 120_00, 81_00, 210_00]
    );
    assert_eq!(lines.iter().map(|l| l.2).sum::<i64>(), 600_00);
    collect(
        &tx,
        &o,
        s.category_pn,
        "1004",
        "2026-09-01",
        NewPayment {
            amount: 600_00,
            promissory_note_id: Some(pn_b),
            ..Default::default()
        },
        lines,
    );
    // The database marks the note paid from its payment.
    let status: String = tx
        .query_row(
            "SELECT status FROM promissory_note WHERE id = ?1",
            [pn_b],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "paid");

    // C pays after the due date: everything goes to the Overdue fund.
    collect(
        &tx,
        &o,
        s.category_pn,
        "1005",
        "2026-10-02",
        NewPayment {
            amount: 350_00,
            promissory_note_id: Some(pn_c),
            ..Default::default()
        },
        vec![(o.overdue, None, 350_00)],
    );
    // The database marks the note paid from its payment.
    let status: String = tx
        .query_row(
            "SELECT status FROM promissory_note WHERE id = ?1",
            [pn_c],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "paid");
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
    assert!(outstanding_lines(&conn, en_b).is_empty());
    assert_eq!(
        outstanding_lines(&conn, en_c)
            .iter()
            .map(|l| l.2)
            .sum::<i64>(),
        350_00
    );

    // Funds: MF got A 25.00 + B 10.00 + 15.00 + C 11.54.
    assert_eq!(fund_balance(&conn, o.mf), 61_54);
    assert_eq!(fund_balance(&conn, o.shirt), 350_00);
    assert_eq!(fund_balance(&conn, o.overdue), 350_00);
    assert_eq!(location_balance(&conn, o.cash), 2_300_00);
    assert_eq!(ledger::books_difference(&conn).unwrap(), 0);

    // A paid note frees the member to take a new one.
    let tx = conn.transaction().unwrap();
    assert!(issue_pn(&tx, &o, c, en_c, 1_00, "2026-11-12").is_ok());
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
    let en = enroll(&tx, &o, &s, session, m, false);
    let lines = pro_rata_lines(650_00, &charge_parts(&s, false));
    collect(
        &tx,
        &o,
        s.category_enroll,
        "001207",
        "2026-08-12",
        NewPayment {
            amount: 650_00,
            enrollment_id: Some(en),
            ..Default::default()
        },
        lines,
    );
    let serial: Option<i64> = tx
        .query_row(
            "SELECT serial FROM collection_receipt WHERE receipt_no = '001207'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(serial, Some(1207));

    // A line naming a fee part must carry that part's fund.
    let mut bad = NewEntry::new(o.sem, EntryKind::Income, "2026-08-12");
    bad.payments.push(NewPayment {
        amount: 25_00,
        enrollment_id: Some(en),
        ..Default::default()
    });
    bad.lines.push(NewLine {
        fund_id: Some(o.sa),
        location_id: Some(o.cash),
        amount: 25_00,
        payment: Some(0),
        fee_part_id: Some(s.fee_parts[0].0), // the MF part
    });
    expect_err(ledger::post_entry(&tx, &bad, NOW), "fee part's fund");

    // A fee note must name the enrollment's own member.
    let other = member(&tx, "2024-0010", "Echo", "Em");
    expect_err(
        issue_pn(&tx, &o, other, en, 1_00, "2026-09-12"),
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
