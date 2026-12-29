// SPDX-License-Identifier: GPL-3.0-or-later
//! Reimbursements, spending above the release and petty cash. All people are
//! invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_app::cash::{self, OpeningInput, OpeningLine, Share, TransferInput};
use orgfin_app::documents::{self, InCharge, Issued};
use orgfin_app::expenses::{self, ExpenseInput, LineInput};
use orgfin_app::files::{self, Target};
use orgfin_app::liquidation::{self, ReceiptInput};
use orgfin_app::petty::{self, FundingInput, GiveBackInput, VoucherInput, VoucherLine};
use orgfin_app::resolutions::{self, ProjectInput, ResolutionInput};
use orgfin_app::semesters::{self, CloseInput, Count, NextSemester};
use orgfin_app::settings::SemesterInput;
use orgfin_app::{overview, papers};

const BY: &str = "Alex Sample";

fn all() -> InCharge {
    InCharge {
        auditor: Some("Dana Checker".into()),
        ..Default::default()
    }
}

/// PHP 5,000.00 in each of two funds, in the bank and on hand, and a project.
fn books() -> (App, i64) {
    let mut a = app();
    let lines = [("MF", "bank"), ("SA", "cash_on_hand")].map(|(f, l)| OpeningLine {
        fund_id: a.fund(f),
        location_id: a.place(l),
        amount: 5_000_00,
    });
    let input = OpeningInput {
        date: "2026-08-10".into(),
        lines: lines.to_vec(),
    };
    cash::opening_balances(a.db(), &input).unwrap();
    let project = ProjectInput {
        name: "Sample Tech Day".into(),
        proposal_no: None,
        proponent_name: None,
        proponent_position: None,
        starts_on: None,
        ends_on: None,
    };
    let project = resolutions::create_project(a.db(), &project).unwrap();
    (a, project)
}

fn resolution(a: &mut App, number: &str) -> i64 {
    let input = ResolutionInput {
        id: None,
        number: number.into(),
        title: "Sample".into(),
        adopted_on: "2026-10-01".into(),
        sponsor_name: None,
        sponsor_position: None,
        notes: None,
        authorized_funds: vec![],
    };
    resolutions::save_resolution(a.db(), &input).unwrap()
}

fn receipt(expense_id: i64, date: &str, reference: Option<&str>, amount: i64) -> ReceiptInput {
    ReceiptInput {
        id: None,
        expense_id,
        date: date.into(),
        reference: reference.map(Into::into),
        particulars: "Packed meals".into(),
        quantity_milli: None,
        unit_cost: None,
        amount,
    }
}

fn expense(a: &App, kind: &str, project_id: i64, resolution: i64, amount: i64) -> ExpenseInput {
    ExpenseInput {
        id: None,
        kind: kind.into(),
        parent_id: None,
        project_id,
        resolution_id: Some(resolution),
        payee_name: "Fin Proponent".into(),
        payee_position: Some("Councilor".into()),
        other_proponents: None,
        purpose: "Meals".into(),
        activity_starts_on: None,
        activity_ends_on: None,
        lines: vec![LineInput {
            particulars: "Meals".into(),
            quantity_milli: None,
            unit_cost: None,
            amount,
        }],
        receipts: vec![],
        contingency: false,
        shares: vec![Share {
            fund_id: a.fund("MF"),
            amount,
        }],
    }
}

/// From the DV to the release. The cash comes from Cash on Hand.
fn pay(a: &mut App, x: i64, day: &str) -> Option<Issued> {
    let store = a.store.clone();
    documents::issue_dv(a.db(), &store, x, day, &all()).unwrap();
    expenses::mark_signed(a.db(), x, day).unwrap();
    expenses::release(a.db(), &store, x, day, &all()).unwrap()
}

fn show(a: &mut App, name: &str, document: i64) {
    let store = a.store.clone();
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, document).unwrap();
    keep(name, &pdf);
    // A liquidation report may keep its signatures for a second page.
    let most = if name.starts_with("lr") { 2 } else { 1 };
    assert!(pages(&pdf) <= most, "{name}");
}

#[test]
fn someone_who_paid_first_is_paid_back() {
    let (mut a, project) = books();
    let store = a.store.clone();
    let res = resolution(&mut a, "21");
    let mut input = expense(&a, "reimbursement", project, res, 750_00);
    refused(expenses::save_expense(a.db(), &input), "receipts");
    input.receipts = vec![
        receipt(0, "2026-10-05", Some("OR 77"), 500_00),
        receipt(0, "2026-10-06", None, 250_00),
    ];
    let x = expenses::save_expense(a.db(), &input).unwrap();

    // Editing keeps the receipts that are still there.
    let old = expenses::get_expense(a.db(), x).unwrap().receipts;
    input.id = Some(x);
    input.receipts = old
        .iter()
        .map(|r| ReceiptInput {
            id: Some(r.id),
            ..receipt(x, &r.date, r.reference.as_deref(), r.amount)
        })
        .collect();
    input.receipts[1].amount = 300_00;
    expenses::save_expense(a.db(), &input).unwrap();
    let d = expenses::get_expense(a.db(), x).unwrap();
    assert_eq!((d.total, d.receipts[1].id), (800_00, old[1].id));
    assert!(
        d.readiness.blocks[0].contains("750.00"),
        "{:?}",
        d.readiness
    );
    input.shares[0].amount = 800_00;
    expenses::save_expense(a.db(), &input).unwrap();

    // The vendor of the second one has no official receipts.
    refused(
        papers::issue_ar(a.db(), &store, old[0].id, "Gia Vendor", "2026-10-07"),
        "official receipt number",
    );
    let ar = papers::issue_ar(a.db(), &store, old[1].id, "Gia Vendor", "2026-10-07").unwrap();
    assert_eq!(ar.number, "ORGFIN-SCS-AR-AY2627-001");
    show(&mut a, "ar.pdf", ar.document_id);
    let mut changed = input.clone();
    changed.receipts[1].amount = 200_00;
    refused(expenses::save_expense(a.db(), &changed), "Void that");
    changed.receipts.pop();
    refused(expenses::save_expense(a.db(), &changed), "Void that");
    // Saving it as it is leaves the signed one alone.
    expenses::save_expense(a.db(), &input).unwrap();

    refused(
        documents::issue_dv(a.db(), &store, x, "2026-10-05", &all()),
        "last receipt",
    );
    let before = a.balance("MF").0;
    let rer = pay(&mut a, x, "2026-10-10").unwrap();
    assert_eq!(rer.number, "ORGFIN-SCS-RER-AY2627-001");
    show(&mut a, "rer.pdf", rer.document_id);
    assert_eq!(before - a.balance("MF").0, 800_00);
    let d = expenses::get_expense(a.db(), x).unwrap();
    assert_eq!(
        (d.stage.as_str(), d.rer_number),
        ("receipts_in", Some(rer.number))
    );
    show(&mut a, "dv-reimbursement.pdf", d.dv_document_id.unwrap());
    refused(
        save_receipt(a.db(), &receipt(x, "2026-10-06", None, 1_00)),
        "complete",
    );
    let locked = a.db().execute("UPDATE expense_receipt SET amount = 1", []);
    assert!(locked.unwrap_err().to_string().contains("A DV was issued"));

    let lr = liquidation::issue_report(a.db(), &store, x, "2026-10-11", &all()).unwrap();
    show(&mut a, "lr-reimbursement.pdf", lr.document_id);
    refused(
        papers::void_ar(a.db(), old[1].id, "2026-10-12", "typo"),
        "liquidation report is issued",
    );
    // Only the report is taken back. The receipts were paid as they are.
    liquidation::reopen(a.db(), x, "2026-10-12", "typo", BY).unwrap();
    assert_eq!(
        expenses::get_expense(a.db(), x).unwrap().stage,
        "receipts_in"
    );
    refused(
        liquidation::reopen(a.db(), x, "2026-10-12", "typo", BY),
        "cancel the DV",
    );

    // The wrong person was paid: cancel, and pay it again.
    let y = expenses::cancel(a.db(), x, "2026-10-12", "wrong payee", BY, true)
        .unwrap()
        .unwrap();
    assert_eq!(a.balance("MF").0, before);
    let d = expenses::get_expense(a.db(), y).unwrap();
    assert_eq!((d.kind.as_str(), d.receipts.len()), ("reimbursement", 2));
    assert_eq!(d.receipts[1].ar_number, Some(ar.number));
    let again = pay(&mut a, y, "2026-10-13").unwrap();
    let replaces: i64 = a
        .db()
        .query_row(
            "SELECT replaces_document_id FROM document WHERE id = ?1",
            [again.document_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(replaces, rer.document_id);
    liquidation::issue_report(a.db(), &store, y, "2026-10-14", &all()).unwrap();
    liquidation::adopt_report(a.db(), y, "2026-10-15", "2026-10-15").unwrap();
    assert_eq!(expenses::get_expense(a.db(), y).unwrap().stage, "closed");
}

#[test]
fn spending_above_the_release_is_paid_by_a_second_dv() {
    let (mut a, project) = books();
    let store = a.store.clone();
    let (first, second) = (resolution(&mut a, "21"), resolution(&mut a, "22"));
    let input = expense(&a, "standard", project, first, 1_000_00);
    let x = expenses::save_expense(a.db(), &input).unwrap();
    assert!(pay(&mut a, x, "2026-10-10").is_none());

    let mut more = expense(&a, "supplemental", project, second, 0);
    more.parent_id = Some(x);
    more.shares = vec![Share {
        fund_id: a.fund("SA"),
        amount: 250_00,
    }];
    let r = receipt(x, "2026-10-11", Some("OR 5"), 1_000_00);
    save_receipt(a.db(), &r).unwrap();
    refused(expenses::save_expense(a.db(), &more), "not more than");
    let extra = save_receipt(a.db(), &receipt(x, "2026-10-11", None, 200_00)).unwrap();
    refused(
        liquidation::finish_receipts(a.db(), &store, x, "2026-10-12", &all(), &None),
        "200.00 more",
    );
    let y = expenses::save_expense(a.db(), &more).unwrap();
    refused(
        expenses::save_expense(a.db(), &more),
        "already being prepared",
    );
    // The amount follows the receipts.
    let fixed = ReceiptInput {
        id: Some(extra),
        ..receipt(x, "2026-10-11", None, 250_00)
    };
    save_receipt(a.db(), &fixed).unwrap();
    let d = expenses::get_expense(a.db(), y).unwrap();
    assert!(
        d.readiness.blocks[0].contains("250.00"),
        "{:?}",
        d.readiness
    );
    more.id = Some(y);
    expenses::save_expense(a.db(), &more).unwrap();
    let d = expenses::get_expense(a.db(), y).unwrap();
    assert_eq!(
        (d.total, d.readiness.blocks.len()),
        (250_00, 0),
        "{:?}",
        d.readiness
    );
    assert_eq!(d.payee_name, "Fin Proponent");

    documents::issue_dv(a.db(), &store, y, "2026-10-12", &all()).unwrap();
    // What the DV was made from can't move under it.
    refused(
        liquidation::delete_receipt(a.db(), x, extra),
        "A DV was issued",
    );
    expenses::mark_signed(a.db(), y, "2026-10-12").unwrap();
    let rer = expenses::release(a.db(), &store, y, "2026-10-13", &all())
        .unwrap()
        .unwrap();
    show(&mut a, "rer-additional.pdf", rer.document_id);

    let l = liquidation::get(a.db(), x, "2026-10-13").unwrap();
    assert_eq!((l.row.released, l.row.spent), (1_250_00, 1_250_00));
    assert_eq!((l.funds.len(), l.additional.len()), (2, 1));
    // Released with the additional payment, so not another row to finish.
    assert_eq!(liquidation::list(a.db(), "2026-10-13").unwrap().len(), 1);
    refused(
        expenses::cancel(a.db(), x, "2026-10-13", "oops", BY, false),
        "receipts are recorded",
    );
    let few = ReceiptInput {
        amount: 100_00,
        ..fixed.clone()
    };
    save_receipt(a.db(), &few).unwrap();
    refused(
        liquidation::finish_receipts(a.db(), &store, x, "2026-10-14", &all(), &None),
        "less than what was paid",
    );
    save_receipt(a.db(), &fixed).unwrap();
    assert!(
        liquidation::finish_receipts(a.db(), &store, x, "2026-10-14", &all(), &None)
            .unwrap()
            .is_none()
    );
    refused(
        expenses::cancel(a.db(), y, "2026-10-14", "oops", BY, false),
        "being liquidated",
    );
    let lr = liquidation::issue_report(a.db(), &store, x, "2026-10-14", &all()).unwrap();
    show(&mut a, "lr-additional.pdf", lr.document_id);
    liquidation::adopt_report(a.db(), x, "2026-10-15", "2026-10-15").unwrap();
    for id in [x, y] {
        assert_eq!(expenses::get_expense(a.db(), id).unwrap().stage, "closed");
    }
    assert_eq!((a.balance("MF").0, a.balance("SA").0), (4_000_00, 4_750_00));
}

fn fund_petty(a: &App, resolution_id: i64, amount: i64) -> FundingInput {
    FundingInput {
        resolution_id,
        date: "2026-10-05".into(),
        funds: vec![Share {
            fund_id: a.fund("SA"),
            amount,
        }],
        from_location: Some(a.place("bank")),
        reference: Some("WS-9".into()),
    }
}

fn voucher(fund_id: i64, amount: i64) -> VoucherInput {
    VoucherInput {
        date: "2026-10-06".into(),
        purpose: "Printing".into(),
        payee: "Hana Runner".into(),
        fund_id,
        lines: vec![VoucherLine {
            particulars: "Certificates".into(),
            reference: None,
            amount,
        }],
    }
}

#[test]
fn petty_cash_is_spent_by_voucher() {
    let (mut a, project) = books();
    let sa = a.fund("SA");
    let store = a.store.clone();
    let res = resolution(&mut a, "21");
    refused(
        petty::issue_voucher(a.db(), &store, &voucher(sa, 1_00), &all()),
        "not set up",
    );
    let into = TransferInput {
        from_location: a.place("bank"),
        to_location: a.place("petty_cash"),
        amount: 100_00,
        date: "2026-10-05".into(),
        reference: None,
    };
    refused(cash::transfer(a.db(), &into), "by a resolution");
    let too_much = fund_petty(&a, res, 5_000_01);
    refused(petty::fund(a.db(), &too_much), "holds PHP 5,000.00");
    let input = fund_petty(&a, res, 1_000_00);
    petty::fund(a.db(), &input).unwrap();
    // Moving the cash changed no fund, only what is free to budget.
    assert_eq!(a.balance("SA"), (5_000_00, 4_000_00));
    assert_eq!(a.cash_in("petty_cash"), 1_000_00);
    petty::set_low(a.db(), Some(200_00)).unwrap();

    refused(
        petty::issue_voucher(a.db(), &store, &voucher(sa, 1_000_01), &all()),
        "short by PHP 0.01",
    );
    let other = VoucherInput {
        fund_id: a.fund("MF"),
        ..voucher(sa, 1_00)
    };
    refused(
        petty::issue_voucher(a.db(), &store, &other, &all()),
        "Choose a fund",
    );
    let pcv = petty::issue_voucher(a.db(), &store, &voucher(sa, 850_00), &all()).unwrap();
    assert_eq!(pcv.number, "ORGFIN-SCS-PCV-AY2627-001");
    show(&mut a, "pcv.pdf", pcv.document_id);
    assert_eq!(a.balance("SA"), (4_150_00, 4_000_00));
    let p = petty::petty_cash(a.db()).unwrap();
    assert_eq!(
        (p.balance, p.budget, p.loose, p.refill),
        (150_00, 150_00, 0, true)
    );
    let o = overview::overview(a.db(), "2026-10-06").unwrap();
    assert!(
        o.reminders.iter().any(|r| r.text.contains("Refill")),
        "{:?}",
        o.reminders
    );
    let j = cash::journal(a.db()).unwrap();
    assert_eq!(j[0].pcv_number.as_deref(), Some(pcv.number.as_str()));
    let moved = j.iter().find(|e| e.kind == "location_transfer").unwrap();
    assert!(!moved.reversible);
    refused(
        cash::reverse(a.db(), moved.id, "2026-10-07", "oops", BY),
        "Petty Cash page",
    );

    // Its files, and a paper for a vendor with no receipts.
    let v = &p.vouchers[0];
    let scan = a.store.dir.join("scan.png");
    sample_png(&scan, 4, 4, [1, 2, 3]);
    files::add(a.db(), &store, Target::Voucher(v.id), &scan).unwrap();
    assert_eq!(petty::petty_cash(a.db()).unwrap().vouchers[0].files, 1);
    let line = v.lines[0].id;
    papers::issue_ar(a.db(), &store, line, "Gia Vendor", "2026-10-07").unwrap();
    refused(
        petty::void_voucher(a.db(), v.id, "2026-10-08", "typo", BY),
        "Void that first",
    );
    papers::void_ar(a.db(), line, "2026-10-08", "typo").unwrap();
    // Printed vouchers don't change.
    let locked = a.db().execute("UPDATE expense_receipt SET amount = 1", []);
    assert!(locked.unwrap_err().to_string().contains("can't change"));

    let funding = p.fundings[0].id;
    refused(
        petty::undo_funding(a.db(), funding, "2026-10-08", "oops", BY),
        "already used PHP 850.00",
    );
    refused(
        resolutions::reverse_allocation(a.db(), funding, "2026-10-08", "oops"),
        "Petty Cash page",
    );
    petty::void_voucher(a.db(), v.id, "2026-10-08", "typo", BY).unwrap();
    refused(
        petty::void_voucher(a.db(), v.id, "2026-10-08", "typo", BY),
        "already void",
    );
    assert_eq!(a.balance("SA"), (5_000_00, 4_000_00));

    // Its budget is for petty cash alone.
    let id = a
        .db()
        .query_row(
            "SELECT id FROM project WHERE kind = 'petty_cash'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_ne!(id, project);
    let wrong = expense(&a, "standard", id, res, 10_00);
    refused(expenses::save_expense(a.db(), &wrong), "Choose a project");
    let out = TransferInput {
        from_location: a.place("petty_cash"),
        to_location: a.place("bank"),
        ..into
    };
    refused(cash::transfer(a.db(), &out), "give cash back");

    let mut back = GiveBackInput {
        date: "2026-10-09".into(),
        funds: vec![Share {
            fund_id: a.fund("SA"),
            amount: 1_000_01,
        }],
        to_location: a.place("bank"),
        reference: None,
    };
    refused(petty::give_back(a.db(), &back), "only PHP 1,000.00");
    back.funds[0].amount = 400_00;
    petty::give_back(a.db(), &back).unwrap();
    assert_eq!(a.cash_in("petty_cash"), 600_00);
    assert_eq!(a.balance("SA"), (5_000_00, 4_400_00));
    // The return first, then what it was returned from.
    let p = petty::petty_cash(a.db()).unwrap();
    refused(
        petty::undo_funding(a.db(), funding, "2026-10-09", "oops", BY),
        "already used",
    );
    petty::undo_funding(a.db(), p.fundings[0].id, "2026-10-09", "oops", BY).unwrap();
    petty::undo_funding(a.db(), funding, "2026-10-09", "oops", BY).unwrap();
    assert_eq!(a.cash_in("petty_cash"), 0);
    assert_eq!(a.balance("SA"), (5_000_00, 5_000_00));
}

#[test]
fn cash_left_in_the_box_counts_toward_a_new_budget() {
    let (mut a, _) = books();
    // An older OrgFin could move cash there with no resolution.
    let (bank, petty_box) = (a.place("bank"), a.place("petty_cash"));
    let tx = a.db().transaction().unwrap();
    let sem = 1;
    orgfin_db::postings::transfer_cash(
        &tx,
        sem,
        bank,
        petty_box,
        300_00,
        "2026-09-01",
        None,
        "2026-09-01T00:00:00Z",
    )
    .unwrap();
    tx.commit().unwrap();
    let p = petty::petty_cash(a.db()).unwrap();
    assert_eq!((p.balance, p.budget, p.loose), (300_00, 0, 300_00));
    let checks = semesters::prepare(a.db(), "2026-10-05").unwrap().checks;
    assert!(checks
        .iter()
        .any(|c| c.title == "PHP 300.00 is in Petty Cash"));

    let res = resolution(&mut a, "21");
    let small = FundingInput {
        from_location: None,
        ..fund_petty(&a, res, 200_00)
    };
    assert_eq!(petty::fund(a.db(), &small).unwrap(), 0);
    let input = fund_petty(&a, res, 500_00);
    assert_eq!(petty::fund(a.db(), &input).unwrap(), 400_00);
    let p = petty::petty_cash(a.db()).unwrap();
    assert_eq!((p.balance, p.budget, p.loose), (700_00, 700_00, 0));
}

#[test]
fn petty_cash_needs_a_new_resolution_each_semester() {
    let (mut a, _) = books();
    let store = a.store.clone();
    let res = resolution(&mut a, "21");
    let input = fund_petty(&a, res, 500_00);
    petty::fund(a.db(), &input).unwrap();
    let sa = a.fund("SA");
    petty::issue_voucher(a.db(), &store, &voucher(sa, 200_00), &all()).unwrap();

    let next = semesters::prepare(a.db(), "2026-12-18").unwrap().next;
    let input = CloseInput {
        date: "2026-12-18".into(),
        by: BY.into(),
        counts: [("cash_on_hand", 5_000_00), ("petty_cash", 300_00)]
            .map(|(place, counted)| Count {
                location_id: a.place(place),
                counted,
                note: None,
            })
            .to_vec(),
        turnover: None,
        next: NextSemester {
            semester: SemesterInput {
                term: "2".into(),
                starts_on: "2027-01-11".into(),
                ends_on: Some("2027-05-28".into()),
                enrollment_ends_on: None,
            },
            ..next
        },
    };
    semesters::close(a.conn.as_mut().unwrap(), &a.store, &input, |_| Ok(())).unwrap();
    let p = petty::petty_cash(a.db()).unwrap();
    assert_eq!((p.balance, p.budget, p.loose), (300_00, 0, 300_00));
    assert!(p.vouchers.is_empty());
    refused(
        petty::issue_voucher(a.db(), &store, &voucher(sa, 1_00), &all()),
        "not set up this semester",
    );
    // The old one still shows its own vouchers.
    let first = semesters::list(a.db()).unwrap()[1].id;
    semesters::view(a.db(), Some(first)).unwrap();
    let p = petty::petty_cash(a.db()).unwrap();
    assert_eq!((p.balance, p.vouchers.len()), (300_00, 1));
}
