// SPDX-License-Identifier: GPL-3.0-or-later
//! From released cash to a closed expense. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_app::cash::{self, OpeningInput, OpeningLine, Share};
use orgfin_app::documents::{self, InCharge};
use orgfin_app::expenses::{self, ExpenseInput, LineInput};
use orgfin_app::liquidation::{self, ReceiptInput};
use orgfin_app::overview;
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationLine, ProjectInput, ResolutionInput,
};

/// PHP 1,000.00 released, 600 from one fund and 400 from another.
fn released() -> (App, i64) {
    let mut a = app();
    let bank = a.place("bank");
    let lines = ["MF", "SA"].map(|f| OpeningLine {
        fund_id: a.fund(f),
        location_id: bank,
        amount: 5_000_00,
    });
    cash::opening_balances(
        a.db(),
        &OpeningInput {
            date: "2026-08-10".into(),
            lines: lines.to_vec(),
        },
    )
    .unwrap();
    let project_id = resolutions::create_project(
        a.db(),
        &ProjectInput {
            name: "Sample Tech Day".into(),
            proposal_no: None,
            proponent_name: None,
            proponent_position: None,
            starts_on: None,
            ends_on: None,
        },
    )
    .unwrap();
    let resolution_id = resolutions::save_resolution(
        a.db(),
        &ResolutionInput {
            id: None,
            number: "21".into(),
            title: "Sample".into(),
            adopted_on: "2026-10-20".into(),
            sponsor_name: None,
            sponsor_position: None,
            notes: None,
            authorized_funds: vec![],
        },
    )
    .unwrap();
    let shares = vec![
        Share {
            fund_id: a.fund("MF"),
            amount: 600_00,
        },
        Share {
            fund_id: a.fund("SA"),
            amount: 400_00,
        },
    ];
    let x = expenses::save_expense(
        a.db(),
        &ExpenseInput {
            kind: "standard".into(),
            parent_id: None,
            receipts: vec![],
            id: None,
            project_id,
            resolution_id: Some(resolution_id),
            payee_name: "Fin Proponent".into(),
            payee_position: Some("Councilor".into()),
            purpose: "Meals".into(),
            activity_starts_on: Some("2026-11-07".into()),
            activity_ends_on: Some("2026-11-08".into()),
            lines: vec![LineInput {
                particulars: "Meals".into(),
                quantity_milli: None,
                unit_cost: None,
                amount: 1_000_00,
            }],
            contingency: false,
            shares,
        },
    )
    .unwrap();
    let store = a.store.clone();
    documents::issue_dv(a.db(), &store, x, "2026-10-21", &InCharge::default()).unwrap();
    expenses::mark_signed(a.db(), x, "2026-10-22").unwrap();
    expenses::withdraw(a.db(), x, bank, "2026-11-03", "WS-1").unwrap();
    expenses::release(a.db(), &store, x, "2026-11-04", &InCharge::default()).unwrap();
    (a, x)
}

fn receipt(expense_id: i64, date: &str, amount: i64) -> ReceiptInput {
    ReceiptInput {
        id: None,
        expense_id,
        date: date.into(),
        reference: Some("OR 1001".into()),
        particulars: "Packed meals".into(),
        quantity_milli: None,
        unit_cost: None,
        amount,
    }
}

fn auditor() -> InCharge {
    InCharge {
        auditor: Some("Dana Checker".into()),
        ..Default::default()
    }
}

#[test]
fn from_receipts_to_a_closed_expense() {
    let (mut a, x) = released();
    let store = a.store.clone();
    let ic = InCharge::default();

    // Seven and fifteen days after the activity ended.
    let l = &liquidation::list(a.db(), "2026-11-15").unwrap()[0];
    assert_eq!(
        (l.receipts_due.as_str(), l.report_due.as_str(), l.overdue),
        ("2026-11-15", "2026-11-23", false)
    );
    assert!(liquidation::list(a.db(), "2026-11-16").unwrap()[0].overdue);
    let o = overview::overview(a.db(), "2026-11-16").unwrap();
    assert!(
        o.reminders.iter().any(|r| r.text.contains("overdue")),
        "{:?}",
        o.reminders
    );

    refused(
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic),
        "at least one receipt",
    );
    let odd = ReceiptInput {
        quantity_milli: Some(10_000),
        unit_cost: Some(50_00),
        ..receipt(x, "2026-11-06", 550_00)
    };
    let first = liquidation::save_receipt(a.db(), &odd).unwrap();
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    assert_eq!(d.receipts[0].flags.len(), 2, "{:?}", d.receipts[0].flags);
    let fixed = ReceiptInput {
        id: Some(first),
        amount: 500_00,
        date: "2026-11-07".into(),
        ..odd
    };
    liquidation::save_receipt(a.db(), &fixed).unwrap();
    let extra = liquidation::save_receipt(a.db(), &receipt(x, "2026-11-08", 500_01)).unwrap();
    refused(
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic),
        "PHP 0.01 more",
    );
    liquidation::delete_receipt(a.db(), x, extra).unwrap();
    liquidation::save_receipt(a.db(), &receipt(x, "2026-11-08", 249_99)).unwrap();
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    assert!(d.receipts.iter().all(|r| r.flags.is_empty()));
    assert_eq!(d.funds.iter().map(|f| f.returned).sum::<i64>(), 250_01);

    let before = (a.balance("MF").0, a.balance("SA").0);
    let crr = liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic)
        .unwrap()
        .unwrap();
    assert_eq!(crr.number, "ORGFIN-SCS-CRR-AY2627-001");
    assert_eq!(a.cash_in("cash_on_hand"), 250_01);
    // The preview and the posting agree.
    assert_eq!(a.balance("MF").0 - before.0, d.funds[0].returned);
    assert_eq!(a.balance("SA").0 - before.1, d.funds[1].returned);
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, crr.document_id).unwrap();
    keep("crr.pdf", &pdf);
    assert_eq!(pages(&pdf), 1);
    refused(
        liquidation::save_receipt(a.db(), &receipt(x, "2026-11-08", 1)),
        "complete",
    );
    refused(
        expenses::cancel(a.db(), x, "2026-11-11", "oops", "Alex Sample", false),
        "being liquidated",
    );

    refused(
        liquidation::issue_report(a.db(), &store, x, "2026-11-12", &ic),
        "The auditor signs",
    );
    let lr = liquidation::issue_report(a.db(), &store, x, "2026-11-12", &auditor()).unwrap();
    assert_eq!(lr.number, "ORGFIN-SCS-LR-AY2627-001");
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, lr.document_id).unwrap();
    keep("lr.pdf", &pdf);
    assert_eq!(pages(&pdf), 1);
    refused(
        liquidation::adopt_report(a.db(), x, "2026-11-11", "2026-11-20"),
        "can't be before",
    );
    liquidation::adopt_report(a.db(), x, "2026-11-18", "2026-11-20").unwrap();
    assert_eq!(expenses::get_expense(a.db(), x).unwrap().stage, "closed");
    refused(
        liquidation::reopen(a.db(), x, "2026-11-21", "late receipt", "Alex Sample"),
        "not yet adopted",
    );
}

#[test]
fn a_mistake_reopens_the_receipts() {
    let (mut a, x) = released();
    let store = a.store.clone();
    let ic = auditor();
    let r = liquidation::save_receipt(a.db(), &receipt(x, "2026-11-07", 900_00)).unwrap();
    let crr = liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic)
        .unwrap()
        .unwrap();
    liquidation::issue_report(a.db(), &store, x, "2026-11-10", &ic).unwrap();
    liquidation::reopen(a.db(), x, "2026-11-11", "wrong amount", "Alex Sample").unwrap();
    assert_eq!(expenses::get_expense(a.db(), x).unwrap().stage, "released");
    assert_eq!(a.cash_in("cash_on_hand"), 0);

    let fixed = ReceiptInput {
        id: Some(r),
        ..receipt(x, "2026-11-07", 950_00)
    };
    liquidation::save_receipt(a.db(), &fixed).unwrap();
    let again = liquidation::finish_receipts(a.db(), &store, x, "2026-11-12", &ic)
        .unwrap()
        .unwrap();
    assert_eq!(again.number, "ORGFIN-SCS-CRR-AY2627-002");
    assert_eq!(a.cash_in("cash_on_hand"), 50_00);
    let replaces: Option<i64> = a
        .db()
        .query_row(
            "SELECT replaces_document_id FROM document WHERE id = ?1",
            [again.document_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(replaces, Some(crr.document_id));

    // Everything spent: no cash comes back and no receipt for it is made.
    liquidation::reopen(a.db(), x, "2026-11-12", "one more receipt", "Alex Sample").unwrap();
    liquidation::save_receipt(a.db(), &receipt(x, "2026-11-08", 50_00)).unwrap();
    assert!(
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-12", &ic)
            .unwrap()
            .is_none()
    );
    liquidation::issue_report(a.db(), &store, x, "2026-11-12", &ic).unwrap();
    // Both papers that were opened again stay on record.
    let void: i64 = a
        .db()
        .query_row(
            "SELECT COUNT(*) FROM document WHERE status = 'void'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(void, 3);
}

#[test]
fn vouchers_are_listed_with_their_status() {
    let (mut a, x) = released();
    let v = documents::list_vouchers(a.db()).unwrap();
    assert_eq!(
        (v.len(), v[0].status.as_str(), v[0].total),
        (1, "released", 1_000_00)
    );
    expenses::cancel(a.db(), x, "2026-11-05", "wrong payee", "Alex Sample", true).unwrap();
    let v = documents::list_vouchers(a.db()).unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].status, "void");
    assert_eq!(v[0].void_reason.as_deref(), Some("wrong payee"));
}

/// Books where the resolution also set the budget: 700 from MF and 400 from
/// SA for an expense of 600 and 400. A second resolution gave the project
/// 300 more, and a second expense waits for 100 of it.
fn budgeted() -> (App, i64) {
    let (mut a, x) = released();
    let project = expenses::get_expense(a.db(), x).unwrap().project_id;
    let first = expenses::get_expense(a.db(), x)
        .unwrap()
        .resolution_id
        .unwrap();
    let second = resolutions::save_resolution(
        a.db(),
        &ResolutionInput {
            id: None,
            number: "22".into(),
            title: "More".into(),
            adopted_on: "2026-10-20".into(),
            sponsor_name: None,
            sponsor_position: None,
            notes: None,
            authorized_funds: vec![],
        },
    )
    .unwrap();
    for (resolution_id, amounts) in [
        (first, &[("MF", 700_00), ("SA", 400_00)][..]),
        (second, &[("MF", 300_00)][..]),
    ] {
        let lines = amounts
            .iter()
            .map(|(f, amount)| AllocationLine {
                project_id: project,
                fund_id: a.fund(f),
                amount: *amount,
            })
            .collect();
        let input = AllocationInput {
            kind: "allocate".into(),
            date: "2026-10-20".into(),
            resolution_id,
            memo: None,
            lines,
        };
        resolutions::allocate(a.db(), &input, true).unwrap();
    }
    let shares = vec![Share {
        fund_id: a.fund("MF"),
        amount: 100_00,
    }];
    expenses::save_expense(
        a.db(),
        &ExpenseInput {
            kind: "standard".into(),
            parent_id: None,
            receipts: vec![],
            id: None,
            project_id: project,
            resolution_id: Some(second),
            payee_name: "Fin Proponent".into(),
            payee_position: None,
            purpose: "Prizes".into(),
            activity_starts_on: None,
            activity_ends_on: None,
            lines: vec![LineInput {
                particulars: "Prizes".into(),
                quantity_milli: None,
                unit_cost: None,
                amount: 100_00,
            }],
            contingency: false,
            shares,
        },
    )
    .unwrap();
    (a, x)
}

/// Spends 900 of the 1,000 released, so 60 comes back to MF and 40 to SA.
fn close(a: &mut App, x: i64) {
    let store = a.store.clone();
    liquidation::save_receipt(a.db(), &receipt(x, "2026-11-07", 900_00)).unwrap();
    liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &InCharge::default()).unwrap();
    liquidation::issue_report(a.db(), &store, x, "2026-11-12", &auditor()).unwrap();
    liquidation::adopt_report(a.db(), x, "2026-11-18", "2026-11-20").unwrap();
}

fn reserved(a: &mut App) -> [i64; 2] {
    ["MF", "SA"].map(|f| {
        let (cash, free) = a.balance(f);
        cash - free
    })
}

#[test]
fn closing_frees_the_leftover_budget() {
    let (mut a, x) = budgeted();
    // Budgets of 1,000 and 400, with 600 and 400 released.
    assert_eq!(reserved(&mut a), [400_00, 0]);
    close(&mut a, x);
    // The second resolution's 300 stays for the expense that waits for it.
    assert_eq!(reserved(&mut a), [300_00, 0]);
    let rows = resolutions::list_allocations(a.db()).unwrap();
    assert_eq!(rows[0].kind, "closeout");
    assert_eq!(
        rows[0].lines.iter().map(|l| l.amount).collect::<Vec<_>>(),
        [-160_00, -40_00]
    );
    refused(
        resolutions::reverse_allocation(a.db(), rows[0].id, "2026-11-21", "oops"),
        "budget is final",
    );
    let first = rows
        .iter()
        .find(|r| r.lines.len() == 2 && r.kind == "allocate")
        .unwrap()
        .id;
    refused(
        resolutions::reverse_allocation(a.db(), first, "2026-11-21", "oops"),
        "budget is final",
    );
}
