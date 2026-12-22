// SPDX-License-Identifier: GPL-3.0-or-later
//! Rules added for the alpha: typed-split income, redoing a mistyped opening
//! balance, and the lock on an issued DV's lines and fund shares.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_db::postings::{self, Opening};

#[test]
fn manual_income_follows_the_typed_split() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let s = schedule(&conn, &o);
    conn.execute(
        "INSERT INTO income_category (code, name, kind) VALUES ('FEES_LUMP', 'Department Fees (lump sum)', 'manual')",
        [],
    )
    .unwrap();
    let cat = conn.last_insert_rowid();
    let tx = conn.transaction().unwrap();
    let post = |category, amount, shares: &[(i64, i64)]| {
        postings::record_manual_income(
            &tx,
            o.sem,
            category,
            o.cash,
            amount,
            shares,
            "2026-08-20",
            None,
            NOW,
        )
    };
    let e = post(cat, 100_00, &[(o.mf, 25_00), (o.pp, 75_00)]).unwrap();
    assert_eq!(
        entry_lines(&tx, e),
        vec![
            (Some(o.mf), Some(o.cash), None, 25_00),
            (Some(o.pp), Some(o.cash), None, 75_00)
        ]
    );
    expect_err(post(cat, 100_00, &[(o.mf, 25_00)]), "totals 2500");
    expect_err(
        post(cat, 10_00, &[(o.mf, 20_00), (o.pp, -10_00)]),
        "more than zero",
    );
    expect_err(
        post(cat, 10_00, &[(o.mf, 5_00), (o.mf, 5_00)]),
        "each fund once",
    );
    // A category with its own rule can't be overridden by a typed split.
    expect_err(
        post(s.category_igp, 10_00, &[(o.mf, 10_00)]),
        "typed fund split",
    );
    expect_err(
        post(s.category_enroll, 10_00, &[(o.mf, 10_00)]),
        "typed fund split",
    );
}

#[test]
fn a_mistyped_opening_balance_can_be_reversed_and_entered_again() {
    let mut conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let tx = conn.transaction().unwrap();
    let open = |amount| {
        let b = [Opening {
            fund_id: o.prev_admin,
            location_id: o.bank,
            amount,
        }];
        postings::opening_balance(&tx, o.sem, "2026-08-10", &b, NOW)
    };
    let wrong = open(10_000_00).unwrap();
    postings::reverse_entry(
        &tx,
        wrong,
        "2026-08-10",
        "typed 10,000 for 100,000",
        "Alex Sample",
        NOW,
    )
    .unwrap();
    open(100_000_00).unwrap();
    assert_eq!(fund_balance(&tx, o.prev_admin), 100_000_00);
    // Once real activity starts, openings are closed for good.
    let t =
        postings::transfer_cash(&tx, o.sem, o.bank, o.cash, 1_00, "2026-08-11", None, NOW).unwrap();
    expect_err(open(1_00), "before any other entry");
    postings::reverse_entry(&tx, t, "2026-08-11", "test", "Alex Sample", NOW).unwrap();
    expect_err(open(1_00), "before any other entry");
}

#[test]
fn issued_dv_lines_and_shares_are_locked() {
    let conn = orgfin_db::open_in_memory().unwrap();
    let o = seed(&conn);
    let (_, x) = simple_expense(&conn, &o, "1", &[(o.mf, 100_00)]);
    for sql in [
        "UPDATE expense_line SET amount = 1 WHERE expense_id = ?1",
        "DELETE FROM expense_line WHERE expense_id = ?1",
        "INSERT INTO expense_line (expense_id, line_no, particulars, amount) VALUES (?1, 9, 'x', 1)",
        "UPDATE expense_fund_share SET amount = 1 WHERE expense_id = ?1",
        "DELETE FROM expense_fund_share WHERE expense_id = ?1",
        "INSERT INTO expense_fund_share (expense_id, fund_id, amount) SELECT ?1, id, 1 FROM fund WHERE code = 'PP'",
    ] {
        expect_err(conn.execute(sql, [x]), "the DV is issued");
    }
}
