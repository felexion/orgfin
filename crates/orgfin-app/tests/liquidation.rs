// SPDX-License-Identifier: GPL-3.0-or-later
//! From released cash to a closed expense. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_app::cash::{self, OpeningInput, OpeningLine, Share};
use orgfin_app::documents::{self, InCharge};
use orgfin_app::expenses::{self, ExpenseInput, LineInput};
use orgfin_app::liquidation::{self, ItemInput, PaperInput, ReceiptInput};
use orgfin_app::overview;
use orgfin_app::papers;
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationLine, ProjectInput, ResolutionInput,
};

/// PHP 1,000.00 released, 600 from one fund and 400 from another.
fn released() -> (App, i64) {
    released_from(app(), [600_00, 400_00])
}

fn released_from(mut a: App, [mf, sa]: [i64; 2]) -> (App, i64) {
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
            amount: mf,
        },
        Share {
            fund_id: a.fund("SA"),
            amount: sa,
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
            other_proponents: None,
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
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic, &None),
        "at least one receipt",
    );
    let odd = ReceiptInput {
        quantity_milli: Some(10_000),
        unit_cost: Some(50_00),
        ..receipt(x, "2026-11-06", 550_00)
    };
    let first = save_receipt(a.db(), &odd).unwrap();
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    assert_eq!(d.receipts[0].flags.len(), 2, "{:?}", d.receipts[0].flags);
    let fixed = ReceiptInput {
        id: Some(first),
        amount: 500_00,
        date: "2026-11-07".into(),
        ..odd
    };
    save_receipt(a.db(), &fixed).unwrap();
    let extra = save_receipt(a.db(), &receipt(x, "2026-11-08", 500_01)).unwrap();
    refused(
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic, &None),
        "PHP 0.01 more",
    );
    liquidation::delete_receipt(a.db(), x, extra).unwrap();
    let other = ReceiptInput {
        reference: Some("OR 1002".into()),
        ..receipt(x, "2026-11-08", 249_99)
    };
    save_receipt(a.db(), &other).unwrap();
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    assert!(d.receipts.iter().all(|r| r.flags.is_empty()));
    assert_eq!(d.funds.iter().map(|f| f.returned).sum::<i64>(), 250_01);

    let before = (a.balance("MF").0, a.balance("SA").0);
    let crr = liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic, &None)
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
        save_receipt(a.db(), &receipt(x, "2026-11-08", 1)),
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
    assert!(pages(&pdf) <= 2);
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
    let r = save_receipt(a.db(), &receipt(x, "2026-11-07", 900_00)).unwrap();
    let crr = liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic, &None)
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
    save_receipt(a.db(), &fixed).unwrap();
    let again = liquidation::finish_receipts(a.db(), &store, x, "2026-11-12", &ic, &None)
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
    save_receipt(a.db(), &receipt(x, "2026-11-08", 50_00)).unwrap();
    assert!(
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-12", &ic, &None)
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
            other_proponents: None,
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
    save_receipt(a.db(), &receipt(x, "2026-11-07", 900_00)).unwrap();
    liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &InCharge::default(), &None)
        .unwrap();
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

fn item(line_id: Option<i64>, particulars: &str, milli: i64, cost: i64, amount: i64) -> ItemInput {
    ItemInput {
        id: None,
        line_id,
        particulars: particulars.into(),
        quantity_milli: Some(milli),
        unit_cost: Some(cost),
        amount,
    }
}

fn paper(expense_id: i64, reference: Option<&str>, items: Vec<ItemInput>) -> PaperInput {
    PaperInput {
        id: None,
        expense_id,
        date: "2026-11-07".into(),
        reference: reference.map(Into::into),
        own_money: false,
        items,
    }
}

#[test]
fn one_receipt_holds_items_of_several_budget_lines() {
    let (mut a, x) = released();
    let store = a.store.clone();
    let ic = auditor();
    a.db()
        .execute(
            "UPDATE expense SET other_proponents = 'Gab Second' WHERE id = ?1",
            [x],
        )
        .unwrap();
    let meals = liquidation::get(a.db(), x, "2026-11-10").unwrap().budget[0].line_id;

    let mut groceries = paper(
        x,
        Some("OR 500"),
        vec![
            item(Some(meals), "Juice", 4_000, 50_00, 200_00),
            item(Some(meals), "Biscuits", 2_000, 75_00, 150_00),
            item(None, "Trash bags", 1_000, 50_00, 50_00),
        ],
    );
    let first = liquidation::save_receipt(a.db(), &groceries).unwrap();
    refused(
        liquidation::save_receipt(a.db(), &paper(x, None, vec![])),
        "at least one item",
    );
    refused(
        liquidation::save_receipt(
            a.db(),
            &paper(
                x,
                None,
                vec![item(Some(meals + 1_000), "Rice", 1_000, 1_00, 1_00)],
            ),
        ),
        "budget line of this expense",
    );
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    assert_eq!(d.receipts.len(), 3);
    assert!(d
        .receipts
        .iter()
        .all(|r| r.paper == first && r.flags.is_empty()));
    assert_eq!((d.budget[0].budget, d.budget[0].spent), (1_000_00, 350_00));

    // A new date and number go to every item, and a dropped item goes away.
    groceries.id = Some(d.receipts[1].id);
    groceries.reference = Some("OR 501".into());
    groceries.date = "2026-11-08".into();
    for (i, r) in groceries.items.iter_mut().zip(&d.receipts) {
        i.id = Some(r.id);
    }
    let bags = groceries.items.pop().unwrap();
    liquidation::save_receipt(a.db(), &groceries).unwrap();
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    assert_eq!(d.receipts.len(), 2);
    assert!(d
        .receipts
        .iter()
        .all(|r| r.reference.as_deref() == Some("OR 501") && r.date == "2026-11-08"));
    // Not even by hand can one item move to another day.
    let moved = a.db().execute(
        "UPDATE expense_receipt SET receipt_date = '2026-11-07' WHERE id = ?1",
        [first],
    );
    assert!(moved.unwrap_err().to_string().contains("same date"));

    // The same receipt entered twice.
    let again = liquidation::save_receipt(
        a.db(),
        &paper(x, Some("or 501 "), vec![ItemInput { id: None, ..bags }]),
    )
    .unwrap();
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    let flagged = d
        .receipts
        .iter()
        .filter(|r| r.flags.iter().any(|f| f.contains("same number")));
    assert_eq!(flagged.count(), 2);
    liquidation::delete_receipt(a.db(), x, again).unwrap();

    // One paper for everything a vendor sold.
    let sweets = liquidation::save_receipt(
        a.db(),
        &paper(
            x,
            None,
            vec![
                item(Some(meals), "Yema", 1_000, 60_00, 60_00),
                item(Some(meals), "Pastillas", 1_000, 40_00, 40_00),
            ],
        ),
    )
    .unwrap();
    let ar = papers::issue_ar(a.db(), &store, sweets + 1, "Gia Vendor", "2026-11-08").unwrap();
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, ar.document_id).unwrap();
    keep("ar-items.pdf", &pdf);
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    let signed = d.receipts.iter().filter(|r| r.ar_number.is_some());
    assert_eq!(signed.count(), 2);
    refused(
        liquidation::delete_receipt(a.db(), x, sweets),
        "Void that Acknowledgement Receipt",
    );

    // The hall was paid by the other proponent, who gets it back from the
    // released cash.
    let mut hall = paper(
        x,
        Some("OR 9"),
        vec![item(None, "Hall rental", 1_000, 1_200_00, 1_200_00)],
    );
    hall.own_money = true;
    let id = liquidation::save_receipt(a.db(), &hall).unwrap();
    hall.id = Some(id);
    hall.items[0] = ItemInput {
        id: Some(id),
        ..item(None, "Hall rental", 1_000, 300_00, 300_00)
    };
    liquidation::save_receipt(a.db(), &hall).unwrap();
    let to = Some("Gab Second".to_owned());
    let crr = liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &ic, &to)
        .unwrap()
        .unwrap();
    // Paying it back moved no cash: 1,000 less 350, 100 and 300.
    assert_eq!(a.cash_in("cash_on_hand"), 250_00);
    let d = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    assert_eq!(d.rer_number.as_deref(), Some("ORGFIN-SCS-RER-AY2627-001"));
    assert_eq!(crr.number, "ORGFIN-SCS-CRR-AY2627-001");
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, d.rer_document_id.unwrap()).unwrap();
    keep("rer-own-money.pdf", &pdf);
    assert_eq!(pages(&pdf), 1);

    let lr = liquidation::issue_report(a.db(), &store, x, "2026-11-12", &ic).unwrap();
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, lr.document_id).unwrap();
    keep("lr-items.pdf", &pdf);
    let data: String = a
        .db()
        .query_row(
            "SELECT data_json FROM document WHERE id = ?1",
            [lr.document_id],
            |r| r.get(0),
        )
        .unwrap();
    let data: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(data["groups"][0]["heading"], "Meals");
    assert_eq!(data["groups"][0]["entries"].as_array().unwrap().len(), 2);
    assert_eq!(data["groups"][1]["heading"], "Not in the budget");
    assert_eq!(data["groups"][1]["entries"][0]["number"], 3);
    assert_eq!(data["paidBack"][0]["amount"], "PHP 300.00");
    assert_eq!(data["proponents"][1], "Gab Second");

    // Opening the receipts again takes back all three papers.
    liquidation::reopen(a.db(), x, "2026-11-12", "wrong price", "Alex Sample").unwrap();
    assert!(expenses::get_expense(a.db(), x)
        .unwrap()
        .rer_number
        .is_none());
    let void: i64 = a
        .db()
        .query_row(
            "SELECT COUNT(*) FROM document WHERE status = 'void'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(void, 3);

    // More than the release can't be paid back from it.
    hall.items[0].amount = 1_000_01;
    liquidation::save_receipt(a.db(), &hall).unwrap();
    refused(
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-12", &ic, &None),
        "more than the",
    );
}

/// A report whose stored PDF is lost is laid out again as it was signed.
#[test]
fn reports_from_before_the_beta_keep_their_layout() {
    let (mut a, x) = released();
    let store = a.store.clone();
    save_receipt(a.db(), &receipt(x, "2026-11-07", 1_000_00)).unwrap();
    liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &auditor(), &None).unwrap();
    let lr = liquidation::issue_report(a.db(), &store, x, "2026-11-12", &auditor()).unwrap();
    let letterhead: String = a
        .db()
        .query_row(
            "SELECT json_extract(data_json, '$.letterhead') FROM document WHERE id = ?1",
            [lr.document_id],
            |r| r.get(0),
        )
        .unwrap();
    let person = serde_json::json!({ "name": "Fin Proponent", "title": "Councilor" });
    let old = serde_json::json!({
        "number": "LR-1", "date": "November 12, 2026", "dvNumber": "DV-1", "project": "Sample",
        "activity": null, "purpose": "Meals", "payee": "Fin Proponent", "position": null,
        "resolution": null, "releasedOn": "November 4, 2026", "released": "PHP 1.00",
        "receipts": [], "spent": "PHP 1.00", "returned": "PHP 0.00", "crrNumber": null, "funds": [],
        "signatories": { "certified": person, "checked": person, "approved": person, "noted": person },
        "letterhead": serde_json::from_str::<serde_json::Value>(&letterhead).unwrap(),
    });
    a.db()
        .execute_batch("DROP TRIGGER document_locked;")
        .unwrap();
    a.db()
        .execute(
            "UPDATE document SET pdf_attachment_id = NULL, data_json = ?1 WHERE id = ?2",
            (old.to_string(), lr.document_id),
        )
        .unwrap();
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, lr.document_id).unwrap();
    keep("lr-alpha.pdf", &pdf);
    assert_eq!(pages(&pdf), 1);
}

/// The funds are listed in another order than they were made in, as happens
/// with a fund that a closing semester adds. The odd centavo still goes to the
/// same fund on paper and in the ledger.
#[test]
fn the_cash_return_receipt_matches_the_ledger() {
    let mut a = app();
    let (mf, sa) = (a.fund("MF"), a.fund("SA"));
    assert!(mf < sa);
    a.db()
        .execute("UPDATE fund SET sort_order = 99 WHERE id = ?1", [mf])
        .unwrap();
    let (mut a, x) = released_from(a, [500_00, 500_00]);
    let store = a.store.clone();
    save_receipt(a.db(), &receipt(x, "2026-11-07", 749_99)).unwrap();
    let preview = liquidation::get(a.db(), x, "2026-11-10").unwrap();
    let crr =
        liquidation::finish_receipts(a.db(), &store, x, "2026-11-10", &InCharge::default(), &None)
            .unwrap()
            .unwrap();
    let lr = liquidation::issue_report(a.db(), &store, x, "2026-11-12", &auditor()).unwrap();
    let posted: Vec<(String, i64)> = a
        .db()
        .prepare(
            "SELECT f.name, l.amount FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
               JOIN fund f ON f.id = l.fund_id WHERE e.kind = 'cash_return' ORDER BY f.sort_order, f.id",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(posted.iter().map(|p| p.1).sum::<i64>(), 250_01);
    let shown: Vec<(String, i64)> = preview
        .funds
        .into_iter()
        .map(|f| (f.fund, f.returned))
        .collect();
    assert_eq!(shown, posted);
    for paper in [crr, lr] {
        let data: String = a
            .db()
            .query_row(
                "SELECT data_json FROM document WHERE id = ?1",
                [paper.document_id],
                |r| r.get(0),
            )
            .unwrap();
        let d: serde_json::Value = serde_json::from_str(&data).unwrap();
        let funds = d["funds"].as_array().unwrap();
        for (row, (fund, amount)) in funds.iter().zip(&posted) {
            assert_eq!(row["fund"], fund.as_str(), "{row}");
            assert_eq!(row["returned"], orgfin_app::text::php(*amount), "{row}");
        }
        assert_eq!(funds.len(), 2);
    }
}
