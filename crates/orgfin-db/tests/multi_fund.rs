// SPDX-License-Identifier: GPL-3.0-or-later
//! Pressure test: a resolution that draws on three funds.
//!
//! One unplanned activity (Sample Tech Day 2026) funded
//! from three funds with exact per-fund amounts:
//!   Membership Fee 3,150.00 + Student Activities 3,415.30
//!   + Programs and Projects 2,716.50 = 9,281.80
//!
//! It walks the expense from allocation to DV, bank withdrawal, release,
//! receipts and cash return, and checks every balance along the way.

// Amounts are written as pesos_centavos, e.g. 3_150_00 = PHP 3,150.00.
#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_db::ledger::{self, LedgerError};
use orgfin_db::numbering;
use orgfin_db::postings::{self, Opening};
use rusqlite::{params, Connection};

const MF_SHARE: i64 = 3_150_00;
const SA_SHARE: i64 = 3_415_30;
const PP_SHARE: i64 = 2_716_50;
const TOTAL: i64 = 9_281_80;

fn opening_balances(conn: &mut Connection, o: &Org, sa_opening: i64) {
    let tx = conn.transaction().unwrap();
    let at_bank = |fund_id, amount| Opening {
        fund_id,
        location_id: o.bank,
        amount,
    };
    postings::opening_balance(
        &tx,
        o.sem,
        "2026-08-10",
        &[
            at_bank(o.prev_admin, 100_000_00),
            at_bank(o.mf, 10_800_00), // 30.00 x 360
            at_bank(o.sa, sa_opening),
            at_bank(o.pp, 28_800_00), // 80.00 x 360
        ],
        NOW,
    )
    .unwrap();
    tx.commit().unwrap();
}

struct Activity {
    res: i64,
    project: i64,
    expense: i64,
}

/// Resolution 21, the unplanned project, its multi-fund allocation and the
/// expense with DV lines and fund shares.
fn adopt_multi_fund(conn: &mut Connection, o: &Org) -> Activity {
    let tx = conn.transaction().unwrap();
    let res = resolution(
        &tx,
        o.ay,
        "21",
        "A Resolution Allocating and Authorizing the Budget Release for Sample Tech Day 2026",
        "2026-10-20",
    );
    tx.execute(
        "INSERT INTO project (semester_id, name, planned, proposal_no, proponent_name, proponent_position,
                              starts_on, ends_on, created_at)
         VALUES (?1, 'Sample Tech Day 2026', 0, 'PRJ-09-SAMPLE', 'Fin Proponent',
                 'Councilor', '2026-11-07', '2026-11-07', ?2)",
        params![o.sem, NOW],
    )
    .unwrap();
    let project = tx.last_insert_rowid();

    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, resolution_id, created_at)
         VALUES (?1, 'allocate', '2026-10-20', ?2, ?3)",
        params![o.sem, res, NOW],
    )
    .unwrap();
    let alloc = tx.last_insert_rowid();
    for (fund, amount) in [(o.mf, MF_SHARE), (o.sa, SA_SHARE), (o.pp, PP_SHARE)] {
        tx.execute(
            "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount) VALUES (?1, ?2, ?3, ?4)",
            params![alloc, project, fund, amount],
        )
        .unwrap();
    }

    tx.execute(
        "INSERT INTO expense (project_id, resolution_id, payee_name, payee_position,
                              purpose, activity_starts_on, activity_ends_on, created_at)
         VALUES (?1, ?2, 'Fin Proponent', 'Councilor',
                 'Participation in Sample Tech Day 2026', '2026-11-07', '2026-11-07', ?3)",
        params![project, res, NOW],
    )
    .unwrap();
    let expense = tx.last_insert_rowid();
    assert_eq!(stage(&tx, expense), "approved");

    // Budget lines that sum to 8,438.00; contingency is computed.
    let lines = [
        ("Delegate registration", Some(8_000), Some(380_00), 3_040_00),
        ("Van rental", Some(1_000), Some(3_900_00), 3_900_00),
        ("Meals", Some(8_000), Some(187_25), 1_498_00),
    ];
    let budget: i64 = lines.iter().map(|l| l.3).sum();
    assert_eq!(budget, 8_438_00);
    for (i, (part, qty, unit, amount)) in lines.iter().enumerate() {
        tx.execute(
            "INSERT INTO expense_line (expense_id, line_no, particulars, quantity_milli, unit_cost, amount)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![expense, i as i64 + 1, part, qty, unit, amount],
        )
        .unwrap();
    }
    let bp: i64 = tx
        .query_row("SELECT contingency_bp FROM org", [], |r| r.get(0))
        .unwrap();
    let cont = contingency(budget, bp);
    assert_eq!(cont, 843_80);
    tx.execute(
        "INSERT INTO expense_line (expense_id, line_no, particulars, amount, is_contingency)
         VALUES (?1, 4, 'Contingency (10%)', ?2, 1)",
        params![expense, cont],
    )
    .unwrap();
    for (fund, amount) in [(o.mf, MF_SHARE), (o.sa, SA_SHARE), (o.pp, PP_SHARE)] {
        tx.execute(
            "INSERT INTO expense_fund_share (expense_id, fund_id, amount) VALUES (?1, ?2, ?3)",
            params![expense, fund, amount],
        )
        .unwrap();
    }
    let (dv_total, shares_total): (i64, i64) = tx
        .query_row(
            "SELECT (SELECT SUM(amount) FROM expense_line WHERE expense_id = ?1),
                    (SELECT SUM(amount) FROM expense_fund_share WHERE expense_id = ?1)",
            [expense],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        dv_total, TOTAL,
        "DV total = budget + contingency = resolution amount"
    );
    assert_eq!(shares_total, TOTAL, "fund shares = resolution amount");
    tx.commit().unwrap();
    Activity {
        res,
        project,
        expense,
    }
}

#[test]
fn multi_fund_lifecycle() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 73_800_00); // 205.00 x 360
    let a = adopt_multi_fund(&mut conn, &o);

    // Allocation leaves the rest of each fund unallocated.
    let unalloc = |conn: &Connection, fund: i64| -> i64 {
        conn.query_row(
            "SELECT unallocated FROM fund_allocation WHERE fund_id = ?1",
            [fund],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(unalloc(&conn, o.mf), 10_800_00 - MF_SHARE);
    assert_eq!(unalloc(&conn, o.sa), 73_800_00 - SA_SHARE);
    assert_eq!(unalloc(&conn, o.pp), 28_800_00 - PP_SHARE);

    // DV: cash check passes, no allocation warnings, number issued.
    let tx = conn.transaction().unwrap();
    ledger::check_dv_cash(&tx, a.expense).unwrap();
    assert!(ledger::allocation_shortfalls(&tx, a.expense)
        .unwrap()
        .is_empty());
    let n = numbering::next_number(&tx, "DV", "2627", "2026-10-21").unwrap();
    assert_eq!(n.number, "ORGFIN-SCS-DV-AY2627-001");
    tx.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, data_json, template_pack,
                               template_version, created_at)
         VALUES ('DV', ?1, ?2, ?3, '2026-10-21', ?4, 'jits-default', '0.1.0', ?5)",
        params![
            n.number,
            n.period_key,
            n.seq,
            r#"{"fund_shares":[{"fund":"MF","amount":315000},{"fund":"SA","amount":341530},{"fund":"PP","amount":271650}],"signatories":{"prepared":"Alex Sample","recommending":"Cris Example","approved":"Prof. Eli Fixture"}}"#,
            NOW
        ],
    )
    .unwrap();
    let dv = tx.last_insert_rowid();
    tx.execute(
        "UPDATE expense SET dv_document_id = ?1 WHERE id = ?2",
        params![dv, a.expense],
    )
    .unwrap();
    assert_eq!(stage(&tx, a.expense), "dv_issued");
    // Milestones must come in order: no release before the DV is signed.
    expect_err(
        tx.execute(
            "UPDATE expense SET released_on = '2026-11-04' WHERE id = ?1",
            [a.expense],
        ),
        "CHECK constraint failed",
    );
    tx.execute(
        "UPDATE expense SET dv_signed_on = '2026-10-22' WHERE id = ?1",
        [a.expense],
    )
    .unwrap();
    tx.commit().unwrap();

    // Signed, then withdrawn from the bank: locations move, funds do not.
    let tx = conn.transaction().unwrap();
    postings::withdraw_for_expense(&tx, a.expense, o.bank, "2026-11-03", Some("WS-000123"), NOW)
        .unwrap();
    assert_eq!(stage(&tx, a.expense), "cash_withdrawn");
    // A second withdrawal for the same DV is refused.
    expect_err(
        postings::withdraw_for_expense(&tx, a.expense, o.bank, "2026-11-03", None, NOW),
        "already been withdrawn",
    );
    tx.commit().unwrap();
    assert_eq!(fund_balance(&conn, o.mf), 10_800_00);
    assert_eq!(location_balance(&conn, o.cash), TOTAL);

    // Release charges each fund its share.
    let tx = conn.transaction().unwrap();
    let release = postings::release_expense(&tx, a.expense, "2026-11-04", NOW).unwrap();
    assert_eq!(stage(&tx, a.expense), "released");
    assert_eq!(
        entry_lines(&tx, release),
        vec![
            (Some(o.mf), Some(o.cash), None, -MF_SHARE),
            (Some(o.sa), Some(o.cash), None, -SA_SHARE),
            (Some(o.pp), Some(o.cash), None, -PP_SHARE),
        ]
    );
    let cited: Option<i64> = tx
        .query_row(
            "SELECT resolution_id FROM journal_entry WHERE id = ?1",
            [release],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cited, Some(a.res), "the release cites Res. 21");
    expect_err(
        postings::release_expense(&tx, a.expense, "2026-11-05", NOW),
        "already released",
    );
    tx.commit().unwrap();
    assert_eq!(fund_balance(&conn, o.mf), 10_800_00 - MF_SHARE);
    assert_eq!(fund_balance(&conn, o.sa), 73_800_00 - SA_SHARE);
    assert_eq!(fund_balance(&conn, o.pp), 28_800_00 - PP_SHARE);
    assert_eq!(location_balance(&conn, o.cash), 0);

    // Receipts: 8,690.00 spent, 591.80 comes back.
    let tx = conn.transaction().unwrap();
    for (date, reference, part, amount) in [
        (
            "2026-11-07",
            "OR-5521",
            "Registration, 8 delegates",
            3_040_00,
        ),
        ("2026-11-07", "OR-0912", "Van rental", 3_900_00),
        ("2026-11-07", "OR-3310", "Meals, 8 pax", 1_750_00),
    ] {
        tx.execute(
            "INSERT INTO expense_receipt (expense_id, receipt_date, reference, particulars, amount, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![a.expense, date, reference, part, amount, NOW],
        )
        .unwrap();
    }
    let spent: i64 = tx
        .query_row(
            "SELECT SUM(amount) FROM expense_receipt WHERE expense_id = ?1",
            [a.expense],
            |r| r.get(0),
        )
        .unwrap();
    let returned = TOTAL - spent;
    assert_eq!(returned, 591_80);

    // The return goes back to each fund in proportion to what it put in.
    let split = pro_rata(returned, &[MF_SHARE, SA_SHARE, PP_SHARE]);
    assert_eq!(split, vec![200_84, 217_76, 173_20]);
    let crr = postings::complete_receipts(&tx, a.expense, "2026-11-12", NOW)
        .unwrap()
        .expect("unspent cash comes back");
    assert_eq!(
        entry_lines(&tx, crr),
        vec![
            (Some(o.mf), Some(o.cash), None, split[0]),
            (Some(o.sa), Some(o.cash), None, split[1]),
            (Some(o.pp), Some(o.cash), None, split[2]),
        ]
    );
    assert_eq!(stage(&tx, a.expense), "receipts_in");
    tx.commit().unwrap();

    // Net spent per fund, as the liquidation report and cash flow statement need it.
    let spent_by_fund: Vec<(i64, i64)> = {
        let mut s = conn
            .prepare("SELECT fund_id, spent FROM project_fund_spent WHERE project_id = ?1 ORDER BY fund_id")
            .unwrap();
        s.query_map([a.project], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(
        spent_by_fund,
        vec![
            (o.mf, MF_SHARE - 200_84),
            (o.sa, SA_SHARE - 217_76),
            (o.pp, PP_SHARE - 173_20)
        ]
    );
    assert_eq!(spent_by_fund.iter().map(|x| x.1).sum::<i64>(), spent);

    // Liquidation report issued, adopted, expense closed.
    let tx = conn.transaction().unwrap();
    expect_err(
        tx.execute(
            "UPDATE expense SET closed_on = '2026-11-20' WHERE id = ?1",
            [a.expense],
        ),
        "CHECK constraint failed",
    );
    let n = numbering::next_number(&tx, "LR", "2627", "2026-11-18").unwrap();
    tx.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, data_json, template_pack,
                               template_version, created_at)
         VALUES ('LR', ?1, ?2, ?3, '2026-11-18', '{}', 'jits-default', '0.1.0', ?4)",
        params![n.number, n.period_key, n.seq, NOW],
    )
    .unwrap();
    let lr = tx.last_insert_rowid();
    tx.execute(
        "UPDATE expense SET lr_document_id = ?1, lr_adopted_on = '2026-11-19', closed_on = '2026-11-20'
          WHERE id = ?2",
        params![lr, a.expense],
    )
    .unwrap();
    assert_eq!(stage(&tx, a.expense), "closed");
    // The project still holds 591.80 allocated; closing returns it.
    assert!(postings::close_out(&tx, a.expense, "2026-11-20", NOW)
        .unwrap()
        .is_some());
    assert!(postings::close_out(&tx, a.expense, "2026-11-20", NOW)
        .unwrap()
        .is_none());
    tx.commit().unwrap();
    assert_eq!(unalloc(&conn, o.mf), 10_800_00 - MF_SHARE + split[0]);
    assert_eq!(unalloc(&conn, o.mf), fund_balance(&conn, o.mf));

    assert_eq!(location_balance(&conn, o.bank), 213_400_00 - TOTAL);
    assert_eq!(location_balance(&conn, o.cash), returned);
    assert_eq!(ledger::books_difference(&conn).unwrap(), 0);
}

#[test]
fn dv_blocked_when_one_fund_is_short() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 3_000_00); // SA holds less than its 3,415.30 share
    let a = adopt_multi_fund(&mut conn, &o);

    let tx = conn.transaction().unwrap();
    match ledger::check_dv_cash(&tx, a.expense) {
        Err(LedgerError::FundShort {
            fund_id, balance, ..
        }) => {
            assert_eq!(fund_id, o.sa);
            assert_eq!(balance, 3_000_00 - SA_SHARE);
        }
        other => panic!("expected FundShort, got {other:?}"),
    }
    drop(tx);

    // Even if the UI skipped the check, the posting itself refuses and rolls back.
    let before = entry_count(&conn);
    let tx = conn.transaction().unwrap();
    sign_dv(&tx, a.expense, "2026-10-22");
    postings::withdraw_for_expense(&tx, a.expense, o.bank, "2026-11-03", None, NOW).unwrap();
    let err = postings::release_expense(&tx, a.expense, "2026-11-04", NOW).unwrap_err();
    assert!(matches!(err, LedgerError::FundShort { fund_id, .. } if fund_id == o.sa));
    drop(tx); // rollback
    assert_eq!(entry_count(&conn), before);
}

#[test]
fn restricted_fund_needs_an_authorizing_resolution() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 73_800_00);

    // No proposal, so the resolution's sponsor is the payee.
    let tx = conn.transaction().unwrap();
    let (res, expense) = simple_expense(&tx, &o, "12", &[(o.prev_admin, 2_000_00)]);
    postings::withdraw_for_expense(&tx, expense, o.bank, "2026-09-04", None, NOW).unwrap();

    let err = postings::release_expense(&tx, expense, "2026-09-05", NOW).unwrap_err();
    assert!(
        matches!(err, LedgerError::RestrictedFundNeedsResolution { fund_id, .. } if fund_id == o.prev_admin)
    );

    tx.execute(
        "INSERT INTO resolution_authorized_fund (resolution_id, fund_id) VALUES (?1, ?2)",
        params![res, o.prev_admin],
    )
    .unwrap();
    postings::release_expense(&tx, expense, "2026-09-05", NOW).unwrap();
    tx.commit().unwrap();
    assert_eq!(fund_balance(&conn, o.prev_admin), 98_000_00);
}

#[test]
fn semester_close_rolls_leftovers_and_locks_the_semester() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 73_800_00);

    let tx = conn.transaction().unwrap();
    let (sem2, prev_sem) = next_semester(&tx, &o);
    postings::close_semester(&tx, o.sem, sem2, "2026-12-18", NOW)
        .unwrap()
        .expect("leftovers to roll");
    tx.commit().unwrap();

    assert_eq!(fund_balance(&conn, prev_sem), 213_400_00);
    assert_eq!(fund_balance(&conn, o.mf), 0);
    assert_eq!(fund_balance(&conn, o.prev_admin), 0);
    assert_eq!(
        location_balance(&conn, o.bank),
        213_400_00,
        "cash by location carries over untouched"
    );
    let status: String = conn
        .query_row("SELECT status FROM semester WHERE id = ?1", [sem2], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(status, "open");

    // The closed semester takes nothing new, at the guard and at the trigger.
    let tx = conn.transaction().unwrap();
    assert!(matches!(
        postings::transfer_cash(&tx, o.sem, o.bank, o.cash, 1_00, "2026-12-19", None, NOW),
        Err(LedgerError::SemesterNotOpen { .. })
    ));
    let raw = tx.execute(
        "INSERT INTO journal_entry (semester_id, kind, entry_date, created_at) VALUES (?1, 'income', '2026-12-19', ?2)",
        params![o.sem, NOW],
    );
    assert!(raw.is_err());
    assert!(tx
        .execute("UPDATE semester SET status = 'open' WHERE id = ?1", [o.sem])
        .is_err());
}

#[test]
fn journal_and_issued_documents_are_locked() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 73_800_00);
    assert!(conn
        .execute("UPDATE journal_line SET amount = amount + 1", [])
        .is_err());
    assert!(conn.execute("DELETE FROM journal_entry", []).is_err());

    let tx = conn.transaction().unwrap();
    let n = numbering::next_number(&tx, "CRR", "2627", "2026-11-12").unwrap();
    tx.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, data_json, template_pack,
                               template_version, created_at)
         VALUES ('CRR', ?1, ?2, ?3, '2026-11-12', '{}', 'jits-default', '0.1.0', ?4)",
        params![n.number, n.period_key, n.seq, NOW],
    )
    .unwrap();
    let doc = tx.last_insert_rowid();
    tx.commit().unwrap();

    assert!(conn
        .execute(
            "UPDATE document SET data_json = '{\"x\":1}' WHERE id = ?1",
            [doc]
        )
        .is_err());
    assert!(conn
        .execute("DELETE FROM document WHERE id = ?1", [doc])
        .is_err());
    conn.execute(
        "UPDATE document SET status = 'void', voided_on = '2026-11-13', void_reason = 'wrong amount' WHERE id = ?1",
        [doc],
    )
    .unwrap();
    assert!(conn
        .execute(
            "UPDATE document SET void_reason = 'changed my mind' WHERE id = ?1",
            [doc]
        )
        .is_err());

    // The next number continues; the voided one keeps its number.
    let tx = conn.transaction().unwrap();
    let n2 = numbering::next_number(&tx, "CRR", "2627", "2026-11-13").unwrap();
    assert_eq!(n2.number, "ORGFIN-SCS-CRR-AY2627-002");
}

/// Books made with 0.2.0, where closing an expense left its budget reserved.
#[test]
fn an_expense_closed_before_the_upgrade_returns_its_budget() {
    let mut conn = Connection::open_in_memory().unwrap();
    orgfin_db::configure(&conn).unwrap();
    orgfin_db::migrations().to_version(&mut conn, 7).unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 73_800_00);
    let a = adopt_multi_fund(&mut conn, &o);
    let tx = conn.transaction().unwrap();
    let paper = |kind: &str, seq: i64| {
        tx.execute(
            "INSERT INTO document (doc_type, number, period_key, seq, issued_on, data_json, template_pack,
                                   template_version, created_at)
             VALUES (?1, ?1 || '-1', '2627', ?2, '2026-10-21', '{}', 'jits-default', '0.2.0', ?3)",
            params![kind, seq, NOW],
        )
        .unwrap();
        tx.last_insert_rowid()
    };
    let (dv, lr) = (paper("DV", 1), paper("LR", 1));
    tx.execute(
        "UPDATE expense SET dv_document_id = ?1 WHERE id = ?2",
        params![dv, a.expense],
    )
    .unwrap();
    tx.execute(
        "UPDATE expense SET dv_signed_on = '2026-10-22' WHERE id = ?1",
        [a.expense],
    )
    .unwrap();
    postings::withdraw_for_expense(&tx, a.expense, o.bank, "2026-11-03", None, NOW).unwrap();
    postings::release_expense(&tx, a.expense, "2026-11-04", NOW).unwrap();
    tx.execute(
        "INSERT INTO expense_receipt (expense_id, receipt_date, reference, particulars, amount, created_at)
         VALUES (?1, '2026-11-07', 'OR-1', 'Van rental', ?2, ?3)",
        params![a.expense, TOTAL - 591_80, NOW],
    )
    .unwrap();
    postings::complete_receipts(&tx, a.expense, "2026-11-12", NOW).unwrap();
    tx.execute(
        "UPDATE expense SET lr_document_id = ?1, lr_adopted_on = '2026-11-19', closed_on = '2026-11-20'
          WHERE id = ?2",
        params![lr, a.expense],
    )
    .unwrap();
    tx.commit().unwrap();
    let reserved = |conn: &Connection| -> i64 {
        conn.query_row(
            "SELECT SUM(allocated_remaining) FROM fund_allocation",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(reserved(&conn), 591_80);
    orgfin_db::migrations().to_latest(&mut conn).unwrap();
    assert_eq!(reserved(&conn), 0);
    let (date, expense): (String, i64) = conn
        .query_row(
            "SELECT entry_date, expense_id FROM allocation_entry WHERE kind = 'closeout'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((date.as_str(), expense), ("2026-11-20", a.expense));
}
