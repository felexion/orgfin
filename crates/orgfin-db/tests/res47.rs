// SPDX-License-Identifier: GPL-3.0-or-later
//! Pressure test: JITS Resolution No. 47, s. 2026-2027.
//!
//! One unplanned activity (AWS Student Community Day Mindanao 2026) funded
//! from three funds with exact per-fund amounts:
//!   Membership Fee 4,920.00 + Student Activities 3,934.70
//!   + Programs and Projects 3,708.40 = 12,563.10
//!
//! It walks the expense from allocation to DV, bank withdrawal, release,
//! receipts and cash return, and checks every balance along the way.

// Amounts are written as pesos_centavos, e.g. 4_920_00 = PHP 4,920.00.
#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_db::ledger::{self, EntryKind, LedgerError, NewEntry};
use orgfin_db::numbering;
use rusqlite::{params, Connection};

const MF_SHARE: i64 = 4_920_00;
const SA_SHARE: i64 = 3_934_70;
const PP_SHARE: i64 = 3_708_40;
const TOTAL: i64 = 12_563_10;

fn opening_balances(conn: &mut Connection, o: &Org, sa_opening: i64) {
    let tx = conn.transaction().unwrap();
    let e = NewEntry::new(o.sem, EntryKind::OpeningBalance, "2026-08-10")
        .line(Some(o.prev_admin), Some(o.bank), 100_000_00)
        .line(Some(o.mf), Some(o.bank), 9_950_00) // 25.00 x 398
        .line(Some(o.sa), Some(o.bank), sa_opening)
        .line(Some(o.pp), Some(o.bank), 29_850_00); // 75.00 x 398
    ledger::post_entry(&tx, &e, NOW).unwrap();
    tx.commit().unwrap();
}

struct Aws {
    res: i64,
    project: i64,
    expense: i64,
}

/// Resolution 47, the unplanned project, its multi-fund allocation and the
/// expense with DV lines and fund shares.
fn adopt_res47(conn: &mut Connection, o: &Org) -> Aws {
    let tx = conn.transaction().unwrap();
    let res = resolution(
        &tx,
        o.ay,
        "47",
        "A Resolution Allocating and Authorizing the Budget Release for AWS Student Community Day Mindanao 2026",
        "2026-10-20",
    );
    tx.execute(
        "INSERT INTO project (semester_id, name, planned, proposal_no, proponent_name, proponent_position,
                              starts_on, ends_on, created_at)
         VALUES (?1, 'AWS Student Community Day Mindanao 2026', 0, 'PRJ-09-SAMPLE', 'Fin Proponent',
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
                 'Participation in AWS Student Community Day Mindanao 2026', '2026-11-07', '2026-11-07', ?3)",
        params![project, res, NOW],
    )
    .unwrap();
    let expense = tx.last_insert_rowid();
    assert_eq!(stage(&tx, expense), "approved");

    // Budget lines (invented) that sum to 11,421.00; contingency is computed.
    let lines = [
        (
            "Delegate registration",
            Some(10_000),
            Some(450_00),
            4_500_00,
        ),
        ("Van rental", Some(1_000), Some(4_800_00), 4_800_00),
        ("Meals", Some(10_000), Some(212_10), 2_121_00),
    ];
    let budget: i64 = lines.iter().map(|l| l.3).sum();
    assert_eq!(budget, 11_421_00);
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
    assert_eq!(cont, 1_142_10);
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
    Aws {
        res,
        project,
        expense,
    }
}

fn release_entry(o: &Org, a: &Aws) -> NewEntry {
    let mut e = NewEntry::new(o.sem, EntryKind::Disbursement, "2026-11-04")
        .line(Some(o.mf), Some(o.cash), -MF_SHARE)
        .line(Some(o.sa), Some(o.cash), -SA_SHARE)
        .line(Some(o.pp), Some(o.cash), -PP_SHARE);
    e.resolution_id = Some(a.res);
    e.expense_id = Some(a.expense);
    e
}

#[test]
fn res47_multi_fund_lifecycle() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 85_570_00); // 215.00 x 398
    let a = adopt_res47(&mut conn, &o);

    // Allocation leaves the rest of each fund unallocated.
    let unalloc = |conn: &Connection, fund: i64| -> i64 {
        conn.query_row(
            "SELECT unallocated FROM fund_allocation WHERE fund_id = ?1",
            [fund],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(unalloc(&conn, o.mf), 9_950_00 - MF_SHARE);
    assert_eq!(unalloc(&conn, o.sa), 85_570_00 - SA_SHARE);
    assert_eq!(unalloc(&conn, o.pp), 29_850_00 - PP_SHARE);

    // DV: cash check passes, no allocation warnings, number issued.
    let tx = conn.transaction().unwrap();
    ledger::check_dv_cash(&tx, a.expense).unwrap();
    assert!(ledger::allocation_shortfalls(&tx, a.expense)
        .unwrap()
        .is_empty());
    let n = numbering::next_number(&tx, "DV", "2627", "2026-10-21").unwrap();
    assert_eq!(n.number, "ORGFIN-JITS-DV-AY2627-001");
    tx.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, data_json, template_pack,
                               template_version, created_at)
         VALUES ('DV', ?1, ?2, ?3, '2026-10-21', ?4, 'jits-default', '0.1.0', ?5)",
        params![
            n.number,
            n.period_key,
            n.seq,
            r#"{"fund_shares":[{"fund":"MF","amount":492000},{"fund":"SA","amount":393470},{"fund":"PP","amount":370840}],"signatories":{"prepared":"Alex Sample","recommending":"Cris Example","approved":"Prof. Eli Fixture"}}"#,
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
    let mut w = NewEntry::new(o.sem, EntryKind::LocationTransfer, "2026-11-03")
        .line(None, Some(o.bank), -TOTAL)
        .line(None, Some(o.cash), TOTAL);
    w.expense_id = Some(a.expense);
    w.reference = Some("WS-000123".into());
    ledger::post_entry(&tx, &w, NOW).unwrap();
    tx.execute(
        "UPDATE expense SET withdrawal_slip_no = 'WS-000123', withdrawn_on = '2026-11-03' WHERE id = ?1",
        [a.expense],
    )
    .unwrap();
    assert_eq!(stage(&tx, a.expense), "cash_withdrawn");
    tx.commit().unwrap();
    assert_eq!(fund_balance(&conn, o.mf), 9_950_00);
    assert_eq!(location_balance(&conn, o.cash), TOTAL);

    // Release charges each fund its share.
    let tx = conn.transaction().unwrap();
    ledger::post_entry(&tx, &release_entry(&o, &a), NOW).unwrap();
    tx.execute(
        "UPDATE expense SET released_on = '2026-11-04' WHERE id = ?1",
        [a.expense],
    )
    .unwrap();
    assert_eq!(stage(&tx, a.expense), "released");
    tx.commit().unwrap();
    assert_eq!(fund_balance(&conn, o.mf), 9_950_00 - MF_SHARE);
    assert_eq!(fund_balance(&conn, o.sa), 85_570_00 - SA_SHARE);
    assert_eq!(fund_balance(&conn, o.pp), 29_850_00 - PP_SHARE);
    assert_eq!(location_balance(&conn, o.cash), 0);

    // Receipts: 11,800.00 spent, 763.10 comes back.
    let tx = conn.transaction().unwrap();
    for (date, reference, part, amount) in [
        (
            "2026-11-07",
            "OR-5521",
            "Registration, 10 delegates",
            4_500_00,
        ),
        ("2026-11-07", "OR-0912", "Van rental", 4_800_00),
        ("2026-11-07", "OR-3310", "Meals, 10 pax", 2_500_00),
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
    assert_eq!(returned, 763_10);

    // The return goes back to each fund in proportion to what it put in.
    let split = pro_rata(returned, &[MF_SHARE, SA_SHARE, PP_SHARE]);
    assert_eq!(split, vec![298_85, 239_00, 225_25]);
    let mut crr = NewEntry::new(o.sem, EntryKind::CashReturn, "2026-11-12")
        .line(Some(o.mf), Some(o.cash), split[0])
        .line(Some(o.sa), Some(o.cash), split[1])
        .line(Some(o.pp), Some(o.cash), split[2]);
    crr.expense_id = Some(a.expense);
    crr.resolution_id = Some(a.res);
    ledger::post_entry(&tx, &crr, NOW).unwrap();
    tx.execute(
        "UPDATE expense SET receipts_complete_on = '2026-11-12' WHERE id = ?1",
        [a.expense],
    )
    .unwrap();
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
            (o.mf, MF_SHARE - 298_85),
            (o.sa, SA_SHARE - 239_00),
            (o.pp, PP_SHARE - 225_25)
        ]
    );
    assert_eq!(spent_by_fund.iter().map(|x| x.1).sum::<i64>(), spent);

    // The project still holds 763.10 allocated until the expense closes; the
    // automatic closeout entry returns it to unallocated.
    let tx = conn.transaction().unwrap();
    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, created_at)
         VALUES (?1, 'closeout', '2026-11-20', ?2)",
        params![o.sem, NOW],
    )
    .unwrap();
    let close = tx.last_insert_rowid();
    for (fund, amount) in [(o.mf, split[0]), (o.sa, split[1]), (o.pp, split[2])] {
        tx.execute(
            "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount) VALUES (?1, ?2, ?3, -?4)",
            params![close, a.project, fund, amount],
        )
        .unwrap();
    }
    // Liquidation report issued, adopted, expense closed.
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
    tx.commit().unwrap();
    assert_eq!(unalloc(&conn, o.mf), 9_950_00 - MF_SHARE + split[0]);
    assert_eq!(unalloc(&conn, o.mf), fund_balance(&conn, o.mf));

    assert_eq!(location_balance(&conn, o.bank), 225_370_00 - TOTAL);
    assert_eq!(location_balance(&conn, o.cash), returned);
    assert_eq!(ledger::books_difference(&conn).unwrap(), 0);
}

#[test]
fn dv_blocked_when_one_fund_is_short() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 3_000_00); // SA holds less than its 3,934.70 share
    let a = adopt_res47(&mut conn, &o);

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
    let w = NewEntry::new(o.sem, EntryKind::LocationTransfer, "2026-11-03")
        .line(None, Some(o.bank), -TOTAL)
        .line(None, Some(o.cash), TOTAL);
    ledger::post_entry(&tx, &w, NOW).unwrap();
    let err = ledger::post_entry(&tx, &release_entry(&o, &a), NOW).unwrap_err();
    assert!(matches!(err, LedgerError::FundShort { fund_id, .. } if fund_id == o.sa));
    drop(tx); // rollback
    assert_eq!(entry_count(&conn), before);
}

#[test]
fn restricted_fund_needs_an_authorizing_resolution() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 85_570_00);

    let tx = conn.transaction().unwrap();
    let res = resolution(
        &tx,
        o.ay,
        "12",
        "A Resolution Authorizing the Budget Release for Project Print",
        "2026-09-02",
    );
    // No project proposal: the resolution's sponsor is the payee.
    tx.execute(
        "UPDATE resolution SET sponsor_name = 'Gio Sponsor', sponsor_position = 'Senator' WHERE id = ?1",
        [res],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO project (semester_id, name, created_at) VALUES (?1, 'Project Print', ?2)",
        params![o.sem, NOW],
    )
    .unwrap();
    let project = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO expense (project_id, resolution_id, payee_name, purpose, created_at)
         SELECT ?1, id, sponsor_name, 'Printing', ?3 FROM resolution WHERE id = ?2",
        params![project, res, NOW],
    )
    .unwrap();
    let expense = tx.last_insert_rowid();
    let mut e = NewEntry::new(o.sem, EntryKind::Disbursement, "2026-09-05").line(
        Some(o.prev_admin),
        Some(o.bank),
        -2_000_00,
    );
    e.resolution_id = Some(res);
    e.expense_id = Some(expense);

    let err = ledger::post_entry(&tx, &e, NOW).unwrap_err();
    assert!(
        matches!(err, LedgerError::RestrictedFundNeedsResolution { fund_id, .. } if fund_id == o.prev_admin)
    );

    tx.execute(
        "INSERT INTO resolution_authorized_fund (resolution_id, fund_id) VALUES (?1, ?2)",
        params![res, o.prev_admin],
    )
    .unwrap();
    ledger::post_entry(&tx, &e, NOW).unwrap();
    tx.commit().unwrap();
    assert_eq!(fund_balance(&conn, o.prev_admin), 98_000_00);
}

#[test]
fn unbalanced_and_cross_semester_entries_are_refused() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let tx = conn.transaction().unwrap();
    let e = NewEntry::new(o.sem, EntryKind::Income, "2026-08-12")
        .line(Some(o.income), Some(o.cash), 500_00)
        .line(Some(o.income), None, 1_00);
    assert!(matches!(
        ledger::post_entry(&tx, &e, NOW),
        Err(LedgerError::Unbalanced { .. })
    ));

    let e = NewEntry::new(o.sem, EntryKind::Income, "2026-08-12").line(None, None, 500_00);
    assert!(matches!(
        ledger::post_entry(&tx, &e, NOW),
        Err(LedgerError::LineWithoutFundOrLocation { .. })
    ));

    // A fund from a planned (next) semester is off limits to ordinary entries.
    tx.execute(
        "INSERT INTO semester (academic_year_id, term, starts_on, ends_on) VALUES (?1, '2', '2027-01-11', '2027-05-28')",
        [o.ay],
    )
    .unwrap();
    let sem2 = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO fund (semester_id, code, name, role) VALUES (?1, 'PREV_SEM', 'Funds from the Previous Semester', 'previous_semester')",
        [sem2],
    )
    .unwrap();
    let prev_sem = tx.last_insert_rowid();
    let e = NewEntry::new(o.sem, EntryKind::Income, "2026-08-12").line(
        Some(prev_sem),
        Some(o.cash),
        1_00,
    );
    assert!(matches!(
        ledger::post_entry(&tx, &e, NOW),
        Err(LedgerError::FundOutsideSemester { .. })
    ));
}

#[test]
fn semester_close_rolls_leftovers_and_locks_the_semester() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    opening_balances(&mut conn, &o, 85_570_00);

    let tx = conn.transaction().unwrap();
    tx.execute(
        "INSERT INTO semester (academic_year_id, term, starts_on, ends_on) VALUES (?1, '2', '2027-01-11', '2027-05-28')",
        [o.ay],
    )
    .unwrap();
    let sem2 = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO fund (semester_id, code, name, role) VALUES (?1, 'PREV_SEM', 'Funds from the Previous Semester', 'previous_semester')",
        [sem2],
    )
    .unwrap();
    let prev_sem = tx.last_insert_rowid();

    // Move every non-zero fund of semester 1 into Funds from the Previous Semester.
    let balances: Vec<(i64, i64)> = {
        let mut s = tx
            .prepare(
                "SELECT fund_id, balance FROM fund_balance WHERE semester_id = ?1 AND balance <> 0",
            )
            .unwrap();
        s.query_map([o.sem], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let total: i64 = balances.iter().map(|b| b.1).sum();
    let mut e = NewEntry::new(o.sem, EntryKind::SemesterClose, "2026-12-18");
    for (fund, bal) in &balances {
        e = e.line(Some(*fund), None, -bal);
    }
    e = e.line(Some(prev_sem), None, total);
    ledger::post_entry(&tx, &e, NOW).unwrap();
    tx.execute(
        "UPDATE semester SET status = 'closed', closed_at = ?1 WHERE id = ?2",
        params![NOW, o.sem],
    )
    .unwrap();
    tx.execute("UPDATE semester SET status = 'open' WHERE id = ?1", [sem2])
        .unwrap();
    tx.commit().unwrap();

    assert_eq!(fund_balance(&conn, prev_sem), 225_370_00);
    assert_eq!(fund_balance(&conn, o.mf), 0);
    assert_eq!(
        location_balance(&conn, o.bank),
        225_370_00,
        "cash by location carries over untouched"
    );

    // The closed semester takes nothing new, at the guard and at the trigger.
    let tx = conn.transaction().unwrap();
    let e = NewEntry::new(o.sem, EntryKind::Income, "2026-12-19").line(
        Some(o.income),
        Some(o.cash),
        1_00,
    );
    assert!(matches!(
        ledger::post_entry(&tx, &e, NOW),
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
    opening_balances(&mut conn, &o, 85_570_00);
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
    assert_eq!(n2.number, "ORGFIN-JITS-CRR-AY2627-002");
}
