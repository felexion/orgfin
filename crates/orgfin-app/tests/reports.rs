// SPDX-License-Identifier: GPL-3.0-or-later
//! The development plan, budget against actual, the audit packet and the
//! report for a meeting. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use std::fs;

use common::*;
use orgfin_app::budgets::{budgets, ProjectBudget};
use orgfin_app::cash::{self, OpeningInput, OpeningLine, Share};
use orgfin_app::documents::{self, InCharge};
use orgfin_app::expenses::{self, ExpenseInput, LineInput};
use orgfin_app::files::{self, Target};
use orgfin_app::liquidation::{self, ReceiptInput};
use orgfin_app::petty::{self, FundingInput, VoucherInput, VoucherLine};
use orgfin_app::plan::{self, ItemInput};
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationLine, ProjectInput, ResolutionInput,
};
use orgfin_app::{meeting, packet, statements};

const DAY: &str = "2026-10-20";

fn people() -> InCharge {
    InCharge {
        auditor: Some("Dana Checker".into()),
        ..Default::default()
    }
}

/// PHP 30,000.00 in the bank, a third of it in a restricted fund.
fn books() -> App {
    let mut a = app();
    let restricted = a.s.funds.iter().find(|f| f.restricted).unwrap().id;
    let bank = a.place("bank");
    let input = OpeningInput {
        date: "2026-08-10".into(),
        lines: [a.fund("MF"), a.fund("SA"), restricted]
            .map(|fund_id| OpeningLine {
                fund_id,
                location_id: bank,
                amount: 10_000_00,
            })
            .to_vec(),
    };
    cash::opening_balances(a.db(), &input).unwrap();
    a
}

fn restricted(a: &App) -> i64 {
    a.s.funds.iter().find(|f| f.restricted).unwrap().id
}

fn details(name: &str) -> ProjectInput {
    ProjectInput {
        name: name.into(),
        proposal_no: None,
        proponent_name: Some("Fin Proponent".into()),
        proponent_position: None,
        starts_on: Some("2026-10-10".into()),
        ends_on: Some("2026-10-11".into()),
    }
}

fn line(particulars: &str, amount: i64) -> LineInput {
    LineInput {
        particulars: particulars.into(),
        quantity_milli: None,
        unit_cost: None,
        amount,
    }
}

fn item(name: &str, committee: Option<&str>, amount: i64, shares: &[(i64, i64)]) -> ItemInput {
    ItemInput {
        id: None,
        committee: committee.map(Into::into),
        details: details(name),
        lines: vec![line("Meals", amount)],
        contingency: true,
        shares: shares
            .iter()
            .map(|(fund_id, amount)| Share {
                fund_id: *fund_id,
                amount: *amount,
            })
            .collect(),
    }
}

fn resolution(a: &mut App, number: &str, funds: &[i64]) -> i64 {
    let input = ResolutionInput {
        id: None,
        number: number.into(),
        title: "A Resolution Releasing the Budget for a Sample Activity".into(),
        adopted_on: "2026-08-12".into(),
        sponsor_name: Some("Hana Sponsor".into()),
        sponsor_position: None,
        notes: None,
        authorized_funds: funds.to_vec(),
    };
    resolutions::save_resolution(a.db(), &input).unwrap()
}

fn row(a: &mut App, name: &str) -> ProjectBudget {
    budgets(a.db(), None)
        .unwrap()
        .into_iter()
        .find(|b| b.name == name)
        .unwrap()
}

/// An expense that took the whole path, with the receipts given.
fn spend(a: &mut App, project: i64, res: i64, amount: i64, receipts: i64) -> i64 {
    let store = a.store.clone();
    let x = ExpenseInput {
        id: None,
        kind: "standard".into(),
        parent_id: None,
        project_id: project,
        resolution_id: Some(res),
        payee_name: "Fin Proponent".into(),
        payee_position: None,
        other_proponents: None,
        purpose: "Meals".into(),
        activity_starts_on: Some("2026-10-10".into()),
        activity_ends_on: Some("2026-10-11".into()),
        lines: vec![line("Meals", amount)],
        receipts: vec![],
        contingency: false,
        shares: vec![Share {
            fund_id: a.fund("SA"),
            amount,
        }],
    };
    let x = expenses::save_expense(a.db(), &x).unwrap();
    documents::issue_dv(a.db(), &store, x, "2026-10-05", &people()).unwrap();
    expenses::mark_signed(a.db(), x, "2026-10-05").unwrap();
    let bank = a.place("bank");
    expenses::withdraw(a.db(), x, bank, "2026-10-05", "WS 3").unwrap();
    expenses::release(a.db(), &store, x, "2026-10-05", &people()).unwrap();
    let r = ReceiptInput {
        id: None,
        expense_id: x,
        date: "2026-10-10".into(),
        reference: Some("OR 7".into()),
        particulars: "Packed meals".into(),
        quantity_milli: None,
        unit_cost: None,
        amount: receipts,
    };
    save_receipt(a.db(), &r).unwrap();
    x
}

fn liquidate(a: &mut App, x: i64) {
    let store = a.store.clone();
    liquidation::finish_receipts(a.db(), &store, x, "2026-10-12", &people(), &None).unwrap();
    liquidation::issue_report(a.db(), &store, x, "2026-10-12", &people()).unwrap();
    liquidation::adopt_report(a.db(), x, "2026-10-13", "2026-10-13").unwrap();
}

#[test]
fn the_plan_is_adopted_reopened_and_printed() {
    let mut a = books();
    let store = a.store.clone();
    let (mf, sa, old) = (a.fund("MF"), a.fund("SA"), restricted(&a));
    refused(
        plan::adopt(a.db(), "2026-08-15", None, true),
        "Add the projects",
    );

    let mut camp = item("Sample Camp", Some("Events"), 5_000_00, &[(sa, 5_000_00)]);
    refused(plan::save_item(a.db(), &camp), "PHP 5,500.00");
    camp.shares = item("", None, 0, &[(sa, 4_000_00), (mf, 1_500_00)]).shares;
    let camp_id = plan::save_item(a.db(), &camp).unwrap();
    refused(plan::save_item(a.db(), &camp), "already a project");
    plan::save_item(
        a.db(),
        &item(
            "Sample Seminar",
            Some("events"),
            1_000_00,
            &[(sa, 1_100_00)],
        ),
    )
    .unwrap();
    plan::save_item(
        a.db(),
        &item("Shirt Fair", Some("Finanse"), 100_00, &[(mf, 110_00)]),
    )
    .unwrap();
    plan::rename_committee(a.db(), "Finanse", "Finance").unwrap();
    refused(
        plan::rename_committee(a.db(), "Finance", "EVENTS"),
        "already a committee",
    );
    let supplies = plan::save_item(
        a.db(),
        &item("Office supplies", None, 200_00, &[(old, 220_00)]),
    )
    .unwrap();

    // One already added this semester joins the plan, unless it has a budget.
    let own = resolutions::create_project(a.db(), &details("Outreach")).unwrap();
    let funded = resolutions::create_project(a.db(), &details("Quiz Night")).unwrap();
    let res = resolution(&mut a, "1", &[]);
    let give = AllocationInput {
        kind: "allocate".into(),
        date: "2026-08-14".into(),
        resolution_id: res,
        memo: None,
        lines: vec![AllocationLine {
            project_id: funded,
            fund_id: mf,
            amount: 300_00,
        }],
    };
    resolutions::allocate(a.db(), &give, true).unwrap();
    let outreach = item("outreach", Some("Events"), 100_00, &[(mf, 110_00)]);
    assert_eq!(plan::save_item(a.db(), &outreach).unwrap(), own);
    let quiz = item("Quiz Night", None, 100_00, &[(mf, 110_00)]);
    refused(plan::save_item(a.db(), &quiz), "set by resolution");

    let p = plan::plan(a.db()).unwrap();
    assert_eq!(p.committees, ["Events", "Finance"]);
    assert_eq!(p.items.last().unwrap().details.name, "Office supplies");
    assert_eq!(p.total, 7_040_00);
    // Nothing is set aside before the adoption.
    assert_eq!(row(&mut a, "Sample Camp").budget, 0);
    let draft = plan::preview(a.db(), &store, "2026-08-14").unwrap();
    keep("dp-draft.pdf", &draft);
    refused(
        plan::issue(a.db(), &store, "2026-08-15", &people()),
        "Adopt the plan first",
    );

    // The restricted fund needs a resolution that names it.
    refused(plan::adopt(a.db(), "2026-08-15", None, true), "restricted");
    refused(
        plan::adopt(a.db(), "2026-08-15", Some(res), true),
        "restricted",
    );
    let allows = resolution(&mut a, "2", &[old]);
    refused(
        plan::adopt(a.db(), "2026-08-11", Some(allows), true),
        "can't",
    );
    assert!(plan::adopt(a.db(), "2026-08-15", Some(allows), false)
        .unwrap()
        .is_empty());
    assert_eq!(plan::plan(a.db()).unwrap().adopted_on, None);
    plan::adopt(a.db(), "2026-08-15", Some(allows), true).unwrap();
    let p = plan::plan(a.db()).unwrap();
    assert_eq!(p.resolution.as_deref(), Some("2"));
    let b = row(&mut a, "Sample Camp");
    assert_eq!((b.budget, b.left, b.planned), (5_500_00, 5_500_00, true));
    assert_eq!(b.committee.as_deref(), Some("Events"));
    assert_eq!(a.balance("SA"), (10_000_00, 10_000_00 - 5_100_00));

    // Adopted, so locked: here, and in the database itself.
    camp.id = Some(camp_id);
    refused(plan::save_item(a.db(), &camp), "Reopen it");
    refused(plan::remove_item(a.db(), camp_id), "Reopen it");
    refused(
        plan::adopt(a.db(), "2026-08-15", Some(allows), true),
        "Reopen it",
    );
    assert!(a
        .db()
        .execute("UPDATE plan_share SET amount = 1", [])
        .is_err());
    assert!(a
        .db()
        .execute("DELETE FROM project_budget_line", [])
        .is_err());
    let entry = resolutions::list_allocations(a.db())
        .unwrap()
        .into_iter()
        .find(|e| e.kind == "dev_plan")
        .unwrap();
    refused(
        resolutions::reverse_allocation(a.db(), entry.id, "2026-08-16", "typo"),
        "Projects page",
    );

    let first = plan::issue(a.db(), &store, "2026-08-16", &people()).unwrap();
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, first.document_id).unwrap();
    keep("dp.pdf", &pdf);
    let second = plan::issue(a.db(), &store, "2026-08-16", &people()).unwrap();
    assert_ne!(first.number, second.number);

    // Reopened, changed and adopted again: only the new budgets count.
    plan::reopen(a.db(), "2026-08-20", "Amended on the floor").unwrap();
    refused(plan::reopen(a.db(), "2026-08-20", "again"), "not adopted");
    let void: i64 = a
        .db()
        .query_row(
            "SELECT COUNT(*) FROM document WHERE doc_type = 'DP' AND status = 'void'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(void, 2);
    assert_eq!(row(&mut a, "Sample Camp").budget, 0);
    camp.lines = vec![line("Meals", 4_000_00)];
    camp.shares = item("", None, 0, &[(sa, 4_400_00)]).shares;
    plan::save_item(a.db(), &camp).unwrap();
    // It was budgeted once, so it stays on record without a budget.
    assert!(plan::remove_item(a.db(), supplies).unwrap());
    plan::adopt(a.db(), "2026-08-20", None, true).unwrap();
    assert_eq!(row(&mut a, "Sample Camp").budget, 4_400_00);
    let gone = row(&mut a, "Office supplies");
    assert_eq!((gone.budget, gone.planned), (0, false));
    assert_eq!(a.balance("SA").1, 10_000_00 - 5_500_00);
}

#[test]
fn an_unused_project_leaves_nothing_behind() {
    let mut a = books();
    let mf = a.fund("MF");
    let id = plan::save_item(
        a.db(),
        &item("Sample Camp", Some("Events"), 100_00, &[(mf, 110_00)]),
    )
    .unwrap();
    assert!(!plan::remove_item(a.db(), id).unwrap());
    let p = plan::plan(a.db()).unwrap();
    assert!(p.items.is_empty() && p.committees.is_empty());
    assert!(budgets(a.db(), None).unwrap().is_empty());
}

#[test]
fn budgets_are_compared_with_what_was_spent() {
    let mut a = books();
    let store = a.store.clone();
    let (mf, sa) = (a.fund("MF"), a.fund("SA"));
    let camp = plan::save_item(
        a.db(),
        &item("Sample Camp", Some("Events"), 1_000_00, &[(sa, 1_100_00)]),
    )
    .unwrap();
    plan::adopt(a.db(), "2026-08-15", None, true).unwrap();
    let res = resolution(&mut a, "1", &[]);
    let x = spend(&mut a, camp, res, 1_000_00, 850_00);
    let b = row(&mut a, "Sample Camp");
    // Released, but the receipts count only once they are reported.
    assert_eq!(
        (b.released, b.returned, b.liquidated, b.left),
        (1_000_00, 0, 0, 100_00)
    );
    liquidate(&mut a, x);
    let b = row(&mut a, "Sample Camp");
    assert_eq!(
        (b.budget, b.released, b.returned),
        (1_100_00, 1_000_00, 150_00)
    );
    // What the expense left is back in its fund. The rest can still be used.
    assert_eq!(
        (b.liquidated, b.left, b.set_aside),
        (850_00, 250_00, 100_00)
    );
    assert!(!b.overspent());

    // As of an earlier day, before the return and the report.
    let then = &budgets(a.db(), Some("2026-10-06")).unwrap()[0];
    assert_eq!(
        (then.budget, then.released, then.returned, then.liquidated),
        (1_100_00, 1_000_00, 0, 0)
    );

    // Paid without a budget, so all of it is over.
    let other = resolutions::create_project(a.db(), &details("Quiz Night")).unwrap();
    let res = resolution(&mut a, "2", &[]);
    spend(&mut a, other, res, 400_00, 400_00);
    let b = row(&mut a, "Quiz Night");
    assert_eq!(
        (b.budget, b.left, b.overspent(), b.planned),
        (0, -400_00, true, false)
    );

    let res = resolution(&mut a, "3", &[]);
    let fund = FundingInput {
        resolution_id: res,
        date: "2026-10-08".into(),
        funds: vec![Share {
            fund_id: mf,
            amount: 500_00,
        }],
        from_location: Some(a.place("bank")),
        reference: Some("Slip 1".into()),
    };
    petty::fund(a.db(), &fund).unwrap();
    let v = VoucherInput {
        date: "2026-10-09".into(),
        purpose: "Printing".into(),
        payee: "Gia Vendor".into(),
        fund_id: mf,
        lines: vec![VoucherLine {
            particulars: "Posters".into(),
            reference: None,
            amount: 120_00,
        }],
    };
    petty::issue_voucher(a.db(), &store, &v, &people()).unwrap();
    let all = budgets(a.db(), None).unwrap();
    let b = all.last().unwrap();
    assert_eq!(
        (b.kind.as_str(), b.released, b.liquidated, b.left),
        ("petty_cash", 120_00, 120_00, 380_00)
    );

    // The report for a meeting holds the same figures.
    let from = meeting::since(a.db(), DAY).unwrap().from;
    assert_eq!(from, "2026-08-10");
    let r = meeting::report(a.db(), &from, DAY, DAY).unwrap();
    assert_eq!(r.budgets.len(), 3);
    let spent: i64 = r.budgets.iter().map(|b| b.released - b.returned).sum();
    assert_eq!(spent, r.statement.cash.paid);
    assert_eq!(r.open.len(), 1);
    assert_eq!(
        (r.open[0].project.as_str(), r.open[0].overdue),
        ("Quiz Night", true)
    );
    assert!(r.notes.is_empty());
    let issue = |a: &mut App, name: &str| {
        meeting::issue(
            a.db(),
            &store,
            name,
            ("2026-08-10", DAY),
            DAY,
            DAY,
            &people(),
        )
    };
    refused(issue(&mut a, " "), "The meeting");
    issue(&mut a, "Regular meeting").unwrap();
    issue(&mut a, "General Assembly").unwrap();
    let last = issue(&mut a, "General Assembly").unwrap();
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, last.document_id).unwrap();
    keep("mr.pdf", &pdf);
    let made = statements::statements(a.db(), DAY).unwrap().issued;
    let state: Vec<_> = made
        .iter()
        .map(|i| (i.meeting.as_deref().unwrap(), i.voided))
        .collect();
    assert_eq!(
        state,
        [
            ("General Assembly", false),
            ("General Assembly", true),
            ("Regular meeting", false)
        ]
    );
    // The next one goes on from there.
    assert_eq!(
        meeting::since(a.db(), "2026-11-20").unwrap().from,
        "2026-10-21"
    );
    assert_eq!(meeting::since(a.db(), DAY).unwrap().from, "2026-08-10");
}

#[test]
fn a_packet_binds_everything_in_order() {
    let mut a = books();
    let store = a.store.clone();
    let sa = a.fund("SA");
    let dir = tempfile::tempdir().unwrap();
    let camp = plan::save_item(
        a.db(),
        &item("Sample Camp", Some("Events"), 1_000_00, &[(sa, 1_100_00)]),
    )
    .unwrap();
    plan::adopt(a.db(), "2026-08-15", None, true).unwrap();
    let res = resolution(&mut a, "7/A", &[]);
    let p = packet::contents(a.db(), res).unwrap();
    assert!(p.parts.is_empty());
    assert_eq!((p.missing.len(), p.notes.len()), (1, 1));
    // Even an empty one can be made: it says what is not there.
    let (name, pdf) = packet::build(a.db(), &store, res, DAY).unwrap();
    assert_eq!(name, "Audit packet, Resolution No. 7-A");
    assert_eq!(pages(&pdf), 1);

    let x = spend(&mut a, camp, res, 1_000_00, 850_00);
    let put = |a: &mut App, target: Target, name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        files::add(a.db(), &store, target, &path).unwrap();
    };
    // The DV stands in for a scan.
    let dv = expenses::get_expense(a.db(), x)
        .unwrap()
        .dv_document_id
        .unwrap();
    let (_, _, scan) = documents::document_pdf(a.db(), &store, dv).unwrap();
    let mut signed = scan.clone();
    signed.extend_from_slice(b"\n% signed\n");
    put(
        &mut a,
        Target::Resolution(res),
        "Resolution 7 signed.pdf",
        &signed,
    );
    let photo = dir.path().join("photo.png");
    sample_png(&photo, 900, 500, [120, 160, 90]);
    files::add(a.db(), &store, Target::Expense(x), &photo).unwrap();
    // A damaged scan, and one in a newer PDF version than ours.
    put(
        &mut a,
        Target::Expense(x),
        "broken.pdf",
        b"%PDF-1.4 nothing else",
    );
    let mut newer = scan.clone();
    newer[5..8].copy_from_slice(b"2.0");
    put(&mut a, Target::Expense(x), "newer.pdf", &newer);

    let p = packet::contents(a.db(), res).unwrap();
    assert_eq!(p.missing, ["The liquidation report is not made yet."]);
    liquidate(&mut a, x);
    let p = packet::contents(a.db(), res).unwrap();
    let what: Vec<&str> = p.parts.iter().map(|p| p.what.as_str()).collect();
    assert_eq!(
        what,
        [
            "Resolution",
            "Disbursement Voucher",
            "Receipt or proof",
            "Receipt or proof",
            "Receipt or proof",
            "Cash Return Receipt",
            "Liquidation Report"
        ]
    );
    assert!(p.missing.is_empty() && p.notes.is_empty());
    let (_, pdf) = packet::build(a.db(), &store, res, DAY).unwrap();
    keep("packet.pdf", &pdf);
    // The first page, and one for each paper but the damaged one.
    assert_eq!(pages(&pdf), 7);
}
