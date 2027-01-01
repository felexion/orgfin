// SPDX-License-Identifier: GPL-3.0-or-later
//! Cash counts, passbook checks, receipt booklets and the statements for a
//! period. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_app::booklets::{self, BookletInput};
use orgfin_app::cash::{
    self, FundTransferInput, IncomeInput, OpeningInput, OpeningLine, Share, TransferInput,
};
use orgfin_app::checks::{self, BankInput, CheckInput};
use orgfin_app::documents::{self, InCharge};
use orgfin_app::enrollment::{self, *};
use orgfin_app::expenses::{self, ExpenseInput, LineInput};
use orgfin_app::liquidation::{self, ReceiptInput};
use orgfin_app::petty::{self, FundingInput, VoucherInput, VoucherLine};
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationLine, ProjectInput, ResolutionInput,
};
use orgfin_app::semesters::{self, CloseInput, Count, NextSemester};
use orgfin_app::settings::{self, AcademicYear, LocationInput, SemesterInput};
use orgfin_app::statements::{self, Statement};
use orgfin_app::{fines, overview, packet, plan};

const BY: &str = "Alex Sample";

fn people() -> InCharge {
    InCharge {
        auditor: Some("Dana Checker".into()),
        ..Default::default()
    }
}

/// PHP 5,000.00 in the bank and PHP 2,000.00 on hand from the start.
fn books() -> App {
    let mut a = app();
    let lines = [
        ("MF", "bank", 3_000_00),
        ("SA", "bank", 2_000_00),
        ("SA", "cash_on_hand", 2_000_00),
    ]
    .map(|(f, l, amount)| OpeningLine {
        fund_id: a.fund(f),
        location_id: a.place(l),
        amount,
    });
    let input = OpeningInput {
        date: "2026-08-10".into(),
        lines: lines.to_vec(),
    };
    cash::opening_balances(a.db(), &input).unwrap();
    a
}

fn income(a: &mut App, date: &str, amount: i64, receipt: Option<&str>) -> i64 {
    let category = a
        .db()
        .query_row(
            "SELECT id FROM income_category WHERE kind = 'manual' ORDER BY id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let input = IncomeInput {
        category_id: category,
        location_id: a.place("cash_on_hand"),
        amount,
        date: date.into(),
        reference: if receipt.is_some() { "" } else { "Slip 3" }.into(),
        receipt_no: receipt.map(Into::into),
        payer: receipt.map(|_| "Bo Donor".into()),
        shares: vec![Share {
            fund_id: a.fund("MF"),
            amount,
        }],
    };
    cash::record_income(a.db(), &input).unwrap()
}

fn bank(a: &App, kind: &str, fund: &str, amount: i64, date: &str) -> BankInput {
    BankInput {
        location_id: a.place("bank"),
        kind: kind.into(),
        fund_id: a.fund(fund),
        amount,
        date: date.into(),
        reference: Some("Passbook".into()),
    }
}

fn check(a: &App, place: &str, date: &str, found: i64) -> CheckInput {
    CheckInput {
        location_id: a.place(place),
        date: date.into(),
        found,
        by: BY.into(),
        note: None,
        pieces: vec![],
        pending: vec![],
    }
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

fn show(a: &mut App, name: &str, document: i64) -> usize {
    let store = a.store.clone();
    let (_, _, pdf) = documents::document_pdf(a.db(), &store, document).unwrap();
    keep(name, &pdf);
    pages(&pdf)
}

fn rows(rows: &[statements::Row]) -> Vec<(&str, i64)> {
    rows.iter().map(|r| (r.name.as_str(), r.amount)).collect()
}

/// Whatever the days, both statements agree with themselves.
fn agrees(s: &Statement) {
    let c = &s.cash;
    assert_eq!(c.beginning + c.received - c.paid, c.ending);
    for r in c.receipts.iter().chain(&c.projects).chain(&c.others) {
        assert_eq!(r.items.iter().map(|i| i.amount).sum::<i64>(), r.amount);
    }
    for f in &s.funds {
        assert_eq!(f.opening + f.received - f.spent + f.transferred, f.closing);
    }
    assert_eq!(s.funds.iter().map(|f| f.closing).sum::<i64>(), c.ending);
}

#[test]
fn money_moves_between_funds_by_resolution() {
    let mut a = books();
    let share = |a: &App, code: &str, amount| Share {
        fund_id: a.fund(code),
        amount,
    };
    let res = resolution(&mut a, "31");
    // MF holds 3,000.00 and SA 4,000.00.
    let good = FundTransferInput {
        resolution_id: res,
        date: "2026-10-05".into(),
        from: vec![share(&a, "MF", 1_000_00), share(&a, "SA", 500_00)],
        to: vec![share(&a, "PREV_ADMIN", 1_500_00)],
    };

    // A look changes nothing.
    assert!(cash::transfer_funds(a.db(), &good, false)
        .unwrap()
        .is_empty());
    assert_eq!(a.balance("MF").0, 3_000_00);
    type Edit = fn(&mut FundTransferInput);
    let cases: [(Edit, &str); 7] = [
        (|i| i.to[0].amount = 1_499_00, "Both must be the same"),
        (|i| i.to[0].amount = -1, "more than zero"),
        (|i| i.to.clear(), "at least one fund"),
        (|i| i.to[0].fund_id = i.from[0].fund_id, "only once"),
        (|i| i.resolution_id = 999, "Choose the resolution"),
        (|i| i.date = "2026-09-30".into(), "can't be before"),
        (
            |i| {
                i.from[0].amount = 3_000_01;
                i.to[0].amount = 3_500_01;
            },
            "is short by PHP 0.01",
        ),
    ];
    for (edit, needle) in cases {
        let mut input = good.clone();
        edit(&mut input);
        refused(cash::transfer_funds(a.db(), &input, true), needle);
    }

    cash::transfer_funds(a.db(), &good, true).unwrap();
    assert_eq!(a.balance("MF").0, 2_000_00);
    assert_eq!(a.balance("SA").0, 3_500_00);
    assert_eq!(a.balance("PREV_ADMIN").0, 1_500_00);
    assert_eq!(a.cash_in("bank"), 5_000_00);

    // It is no receipt and no payment, and the funds' report shows it.
    let s = statements::statement(a.db(), "2026-10-01", "2026-10-31").unwrap();
    agrees(&s);
    assert_eq!((s.cash.received, s.cash.paid), (0, 0));
    let moved = |s: &Statement, name: &str| {
        let f = s.funds.iter().find(|f| f.name.starts_with(name)).unwrap();
        (f.received, f.spent, f.transferred)
    };
    assert_eq!(moved(&s, "Membership"), (0, 0, -1_000_00));
    let p = packet::contents(a.db(), res).unwrap();
    assert!(p.notes[0].contains("moved money between funds"));

    // Out of a restricted fund only when the resolution says so.
    let back = FundTransferInput {
        from: vec![share(&a, "PREV_ADMIN", 100_00)],
        to: vec![share(&a, "MF", 100_00)],
        ..good.clone()
    };
    refused(cash::transfer_funds(a.db(), &back, true), "is restricted");

    let e = cash::journal(a.db()).unwrap().remove(0);
    assert_eq!(e.kind, "fund_transfer");
    assert_eq!(e.resolution.as_deref(), Some("31"));
    assert!(e.reversible);
    cash::reverse(a.db(), e.id, "2026-10-06", "typo", BY).unwrap();
    assert_eq!(a.balance("MF").0, 3_000_00);
    assert_eq!(a.balance("PREV_ADMIN").0, 0);
    let p = packet::contents(a.db(), res).unwrap();
    assert!(p.notes[0].contains("No payment was made"));
    agrees(&statements::statement(a.db(), "2026-10-01", "2026-10-31").unwrap());
}

/// The money set aside for a project may still move, after a warning.
#[test]
fn moving_budgeted_money_warns() {
    let mut a = books();
    let res = resolution(&mut a, "32");
    let project = ProjectInput {
        name: "Sample Fair".into(),
        proposal_no: None,
        proponent_name: None,
        proponent_position: None,
        starts_on: None,
        ends_on: None,
    };
    let project_id = resolutions::create_project(a.db(), &project).unwrap();
    let (mf, sa) = (a.fund("MF"), a.fund("SA"));
    let budget = resolutions::AllocationInput {
        kind: "allocate".into(),
        date: "2026-10-02".into(),
        resolution_id: res,
        memo: None,
        lines: vec![resolutions::AllocationLine {
            project_id,
            fund_id: mf,
            amount: 2_500_00,
        }],
    };
    resolutions::allocate(a.db(), &budget, true).unwrap();
    let input = FundTransferInput {
        resolution_id: res,
        date: "2026-10-05".into(),
        from: vec![Share {
            fund_id: mf,
            amount: 1_000_00,
        }],
        to: vec![Share {
            fund_id: sa,
            amount: 1_000_00,
        }],
    };
    let warnings = cash::transfer_funds(a.db(), &input, false).unwrap();
    assert!(warnings[0].contains("PHP 500.00 more than its cash"));
    cash::transfer_funds(a.db(), &input, true).unwrap();
    assert_eq!(a.balance("MF"), (2_000_00, -500_00));
}

#[test]
fn cash_is_counted_on_any_day() {
    let mut a = books();
    income(&mut a, "2026-09-05", 500_00, None);
    let mut c = check(&a, "cash_on_hand", "2026-09-01", 2_000_00);
    c.pieces = vec![(1000_00, 2), (500_00, 0)];
    let id = checks::save(a.db(), &c).unwrap();
    let all = checks::checks(a.db()).unwrap();
    assert_eq!(
        (all.checks[0].expected, all.checks[0].difference),
        (2_000_00, 0)
    );
    assert_eq!(all.checks[0].pieces, [(1000_00, 2)]);
    // Money moved after that day.
    let box_now = |a: &mut App| {
        checks::checks(a.db())
            .unwrap()
            .places
            .into_iter()
            .find(|p| p.kind == "cash_on_hand")
            .unwrap()
    };
    assert!(box_now(&mut a).checked.is_none());

    c.pieces = vec![(1000_00, 1)];
    refused(checks::save(a.db(), &c), "add up");
    let mut short = check(&a, "cash_on_hand", "2026-09-06", 2_480_00);
    refused(checks::save(a.db(), &short), "short by PHP 20.00");
    short.note = Some("Change given twice".into());
    checks::save(a.db(), &short).unwrap();
    let now = box_now(&mut a);
    assert_eq!(now.balance, 2_500_00);
    assert_eq!(now.checked.unwrap().difference(), -20_00);

    // A late entry for an earlier day makes the count stale again.
    let late = income(&mut a, "2026-09-02", 10_00, None);
    assert!(box_now(&mut a).checked.is_none());
    cash::reverse(a.db(), late, "2026-09-07", "typo", BY).unwrap();
    assert!(box_now(&mut a).checked.is_none());

    checks::remove(a.db(), id).unwrap();
    refused(checks::remove(a.db(), id), "does not exist");
    assert_eq!(checks::checks(a.db()).unwrap().checks.len(), 1);
    let changed = a.db().execute("UPDATE cash_check SET found = 1", []);
    assert!(changed.is_err());
}

#[test]
fn the_passbook_is_checked_against_the_books() {
    let mut a = books();
    let deposit = TransferInput {
        from_location: a.place("cash_on_hand"),
        to_location: a.place("bank"),
        amount: 1_000_00,
        date: "2026-09-29".into(),
        reference: Some("Slip 8".into()),
    };
    let deposit = cash::transfer(a.db(), &deposit).unwrap();

    let place = a.place("bank");
    let sheet = checks::sheet(a.db(), place, "2026-09-30").unwrap();
    assert_eq!((sheet.expected, sheet.lines.len()), (6_000_00, 2));
    // The passbook shows interest and tax, and not the deposit yet.
    let mut c = check(&a, "bank", "2026-09-30", 5_010_00);
    c.pending = vec![deposit];
    refused(checks::save(a.db(), &c), "over by PHP 10.00");
    let mut wrong = bank(&a, "interest", "INCOME", 12_50, "2026-09-30");
    wrong.location_id = a.place("cash_on_hand");
    assert!(checks::record_bank(a.db(), &wrong).is_err());
    wrong.location_id = place;
    wrong.amount = -12_50;
    refused(checks::record_bank(a.db(), &wrong), "more than zero");
    wrong.amount = 12_50;
    let interest = checks::record_bank(a.db(), &wrong).unwrap();
    let short = bank(&a, "tax", "MISC", 2_50, "2026-09-30");
    refused(checks::record_bank(a.db(), &short), "short");
    let tax = bank(&a, "tax", "INCOME", 2_50, "2026-09-30");
    checks::record_bank(a.db(), &tax).unwrap();
    checks::save(a.db(), &c).unwrap();
    let all = checks::checks(a.db()).unwrap();
    assert_eq!(
        (all.checks[0].pending, all.checks[0].difference),
        (1_000_00, 0)
    );
    assert!(all.places[0].checked.is_some());

    // Next time only what is new, and what was still on its way.
    let sheet = checks::sheet(a.db(), place, "2026-10-31").unwrap();
    assert_eq!(sheet.last_check.as_deref(), Some("2026-09-30"));
    assert_eq!(sheet.lines.len(), 1);
    assert!(sheet.lines[0].waiting);
    let mut later = check(&a, "bank", "2026-10-31", 6_010_00);
    checks::save(a.db(), &later).unwrap();
    later.pending = vec![deposit];
    refused(checks::save(a.db(), &later), "no longer in the list");

    // A wrong entry is undone like any other, and leaves nothing to check.
    cash::reverse(a.db(), interest, "2026-10-31", "typo", BY).unwrap_err();
    let extra = bank(&a, "charge", "MF", 5_00, "2026-11-02");
    let extra = checks::record_bank(a.db(), &extra).unwrap();
    let j = cash::journal(a.db()).unwrap();
    assert_eq!(j[0].bank_type.as_deref(), Some("charge"));
    assert!(j[0].reversible);
    cash::reverse(a.db(), extra, "2026-11-03", "typo", BY).unwrap();
    assert!(checks::sheet(a.db(), place, "2026-11-30")
        .unwrap()
        .lines
        .is_empty());
}

#[test]
fn booklets_follow_their_receipts() {
    let mut a = books();
    let booklet = |first: &str, last: &str, on: &str| BookletInput {
        id: None,
        first_no: first.into(),
        last_no: last.into(),
        started_on: on.into(),
    };
    assert_eq!(booklets::booklets(a.db()).unwrap().next_no, None);
    refused(
        booklets::save(a.db(), &booklet("0010", "0001", "2026-08-10")),
        "before the first",
    );
    refused(
        booklets::save(a.db(), &booklet("A1", "A9", "2026-08-10")),
        "digits only",
    );
    let one = booklets::save(a.db(), &booklet("0001", "0012", "2026-08-10")).unwrap();
    refused(
        booklets::save(a.db(), &booklet("0010", "0030", "2026-09-10")),
        "in use at the same time",
    );
    booklets::save(a.db(), &booklet("0501", "0550", "2026-09-10")).unwrap();

    // Other income uses the same booklets.
    income(&mut a, "2026-09-01", 100_00, Some("0001"));
    enrollment::void_receipt(a.db(), None, "0002", "2026-09-01").unwrap();
    let paid = income(&mut a, "2026-09-02", 100_00, Some("0005"));
    let b = booklets::booklets(a.db()).unwrap();
    let first = b.booklets.iter().find(|b| b.id == one).unwrap();
    assert_eq!((first.used, first.spoiled, first.left), (3, 1, 7));
    assert_eq!(first.gaps, ["0003 to 0004"]);
    assert_eq!(
        (b.next_no.as_deref(), b.left, b.few),
        (Some("0006"), 57, false)
    );
    assert_eq!(
        fines::sheet(a.db()).unwrap().next_receipt_no.as_deref(),
        Some("0006")
    );
    // A receipt undone frees its number.
    cash::reverse(a.db(), paid, "2026-09-02", "typo", BY).unwrap();
    assert_eq!(
        booklets::booklets(a.db()).unwrap().next_no.as_deref(),
        Some("0003")
    );

    // The last page leads to the next booklet.
    income(&mut a, "2026-09-12", 100_00, Some("0012"));
    let b = booklets::booklets(a.db()).unwrap();
    assert_eq!((b.next_no.as_deref(), b.left), (Some("0501"), 50));
    let said = |a: &mut App| {
        overview::overview(a.db(), "2026-10-01")
            .unwrap()
            .reminders
            .iter()
            .any(|r| r.text.contains("booklet"))
    };
    assert!(!said(&mut a));
    income(&mut a, "2026-09-13", 100_00, Some("0545"));
    assert!(booklets::booklets(a.db()).unwrap().few);
    assert!(said(&mut a));

    // A number in no booklet, and a booklet that starts over.
    income(&mut a, "2026-09-14", 100_00, Some("0901"));
    assert_eq!(
        booklets::booklets(a.db()).unwrap().loose[0].receipt_no,
        "0901"
    );
    refused(
        booklets::put_away(a.db(), one, Some("2026-09-11")),
        "after that day",
    );
    booklets::put_away(a.db(), one, Some("2026-09-12")).unwrap();
    let again = booklets::save(a.db(), &booklet("0001", "0050", "2026-09-15")).unwrap();
    refused(
        booklets::put_away(a.db(), one, None),
        "in use at the same time",
    );
    let b = booklets::booklets(a.db()).unwrap();
    let new = b.booklets.iter().find(|b| b.id == again).unwrap();
    assert_eq!((new.used, new.left), (0, 50));
    booklets::remove(a.db(), again).unwrap();
}

/// An enrollment day, a release with cash returned, petty cash, and what the
/// bank did.
fn busy(a: &mut App) {
    let store = a.store.clone();
    let (mf, sa) = (a.fund("MF"), a.fund("SA"));
    enrollment::save_fee_schedule(
        a.db(),
        &[FeeItem {
            id: None,
            name: "Membership fee".into(),
            optional: false,
            parts: vec![
                FeePart {
                    fund_id: mf,
                    amount: 30_00,
                },
                FeePart {
                    fund_id: sa,
                    amount: 270_00,
                },
            ],
        }],
    )
    .unwrap();
    let day = SessionInput {
        day: 1,
        date: "2026-08-12".into(),
        first_receipt_no: "0001".into(),
        opening_cash: 0,
        collectors: vec![BY.into()],
    };
    let session = enrollment::start_session(a.db(), &day).unwrap();
    for (i, last) in ["Abad", "Baluyot", "Cruz"].iter().enumerate() {
        let m = MemberInput {
            id: None,
            student_id: format!("26-000{i}"),
            last_name: (*last).into(),
            first_name: "Ana".into(),
            middle_name: None,
            suffix: None,
            year_level: "1".into(),
            course_id: None,
            track_id: None,
            old_track: None,
        };
        let member_id = enrollment::save_member(a.db(), &m).unwrap();
        let pay = CollectInput {
            session_id: session,
            member_id,
            optional_items: vec![],
            amount: 300_00,
            receipt_no: format!("000{}", i + 1),
            date: "2026-08-12".into(),
            received_by: None,
        };
        enrollment::collect(a.db(), &pay).unwrap();
    }
    enrollment::end_session(a.db(), session, 900_00, &[]).unwrap();

    let project = ProjectInput {
        name: "Sample Tech Day".into(),
        proposal_no: None,
        proponent_name: None,
        proponent_position: None,
        starts_on: None,
        ends_on: None,
    };
    let project = resolutions::create_project(a.db(), &project).unwrap();
    let res = resolution(a, "21");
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
        activity_starts_on: None,
        activity_ends_on: None,
        lines: vec![LineInput {
            particulars: "Meals".into(),
            quantity_milli: None,
            unit_cost: None,
            amount: 1_000_00,
        }],
        receipts: vec![],
        contingency: false,
        shares: vec![Share {
            fund_id: sa,
            amount: 1_000_00,
        }],
    };
    let x = expenses::save_expense(a.db(), &x).unwrap();
    documents::issue_dv(a.db(), &store, x, "2026-10-05", &people()).unwrap();
    expenses::mark_signed(a.db(), x, "2026-10-05").unwrap();
    expenses::release(a.db(), &store, x, "2026-10-05", &people()).unwrap();
    let r = ReceiptInput {
        id: None,
        expense_id: x,
        date: "2026-10-06".into(),
        reference: Some("OR 7".into()),
        particulars: "Packed meals".into(),
        quantity_milli: None,
        unit_cost: None,
        amount: 850_00,
    };
    save_receipt(a.db(), &r).unwrap();
    liquidation::finish_receipts(a.db(), &store, x, "2026-11-04", &people(), &None).unwrap();
    liquidation::issue_report(a.db(), &store, x, "2026-11-04", &people()).unwrap();
    liquidation::adopt_report(a.db(), x, "2026-11-05", "2026-11-05").unwrap();

    let petty_res = resolution(a, "22");
    let fund = FundingInput {
        resolution_id: petty_res,
        date: "2026-10-08".into(),
        funds: vec![Share {
            fund_id: mf,
            amount: 500_00,
        }],
        from_location: Some(a.place("cash_on_hand")),
        reference: None,
    };
    petty::fund(a.db(), &fund).unwrap();
    let v = VoucherInput {
        date: "2026-10-09".into(),
        purpose: "Printing".into(),
        payee: "Gia Vendor".into(),
        fund_id: mf,
        lines: vec![VoucherLine {
            particulars: "Posters".into(),
            reference: Some("OR 9".into()),
            amount: 120_00,
        }],
    };
    petty::issue_voucher(a.db(), &store, &v, &people()).unwrap();
    for b in [
        bank(a, "interest", "INCOME", 12_50, "2026-10-31"),
        bank(a, "tax", "INCOME", 2_50, "2026-10-31"),
        bank(a, "charge", "MF", 50_00, "2026-10-31"),
    ] {
        checks::record_bank(a.db(), &b).unwrap();
    }
}

#[test]
fn the_statements_follow_the_journal() {
    let mut a = books();
    let store = a.store.clone();
    busy(&mut a);
    income(&mut a, "2026-09-05", 400_00, Some("0004"));
    // Undone in the same days, so it is in no note.
    let wrong = income(&mut a, "2026-09-06", 70_00, None);
    cash::reverse(a.db(), wrong, "2026-09-07", "typo", BY).unwrap();

    let s = statements::statement(a.db(), "2026-08-10", "2026-11-30").unwrap();
    agrees(&s);
    let c = &s.cash;
    // The opening balances are the beginning, though typed for the same day.
    assert_eq!((c.beginning, c.received), (7_000_00, 1_312_50));
    assert_eq!(rows(&c.projects), [("Sample Tech Day", 850_00)]);
    assert_eq!(c.projects[0].items.len(), 2);
    assert!(c.projects[0].items[1]
        .particulars
        .contains("Cash returned by"));
    assert_eq!(
        rows(&c.others),
        [
            ("Withholding tax", 2_50),
            ("Bank charges", 50_00),
            ("Petty cash", 120_00)
        ]
    );
    let notes: Vec<usize> = c
        .receipts
        .iter()
        .chain(&c.projects)
        .chain(&c.others)
        .map(|r| r.note)
        .collect();
    assert_eq!(notes, (1..=notes.len()).collect::<Vec<_>>());
    let day = c
        .receipts
        .iter()
        .flat_map(|r| &r.items)
        .find(|i| i.particulars.contains("3 receipts"))
        .unwrap();
    assert_eq!(day.reference.as_deref(), Some("0001 to 0003"));
    assert!(c.actual.is_none());

    // Any other days start where the ones before ended.
    let one = statements::statement(a.db(), "2026-08-10", "2026-10-31").unwrap();
    let two = statements::statement(a.db(), "2026-11-01", "2026-11-30").unwrap();
    agrees(&one);
    agrees(&two);
    assert_eq!(one.cash.ending, two.cash.beginning);
    assert_eq!(rows(&two.cash.projects), [("Sample Tech Day", -150_00)]);
    for (x, y) in one.funds.iter().zip(&two.funds) {
        assert_eq!(x.closing, y.opening);
    }
    refused(
        statements::statement(a.db(), "2026-11-01", "2026-10-01"),
        "can't be before",
    );

    // Every place is checked: PHP 20.00 is missing from the box.
    let places = checks::checks(a.db()).unwrap().places;
    for p in places {
        let mut c = check(&a, &p.kind, "2026-11-30", p.balance);
        if p.kind == "cash_on_hand" {
            c.found -= 20_00;
            c.note = Some("One bill can't be found".into());
        }
        checks::save(a.db(), &c).unwrap();
    }
    let s = statements::statement(a.db(), "2026-08-10", "2026-11-30").unwrap();
    assert_eq!(s.cash.difference, Some(-20_00));
    assert_eq!(s.cash.actual, Some(s.cash.ending - 20_00));
    let early = statements::statement(a.db(), "2026-08-10", "2026-10-31").unwrap();
    assert!(early.cash.actual.is_none());

    let days = ("2026-08-10", "2026-11-30");
    refused(
        statements::issue(a.db(), &store, "SCF", days, "2026-11-29", &people()),
        "can't be before",
    );
    let scf = statements::issue(a.db(), &store, "SCF", days, "2026-12-01", &people()).unwrap();
    assert_eq!(scf.number, "ORGFIN-SCS-SCF-AY2627-001");
    assert_eq!(show(&mut a, "scf.pdf", scf.document_id), 2);
    let fm = statements::issue(a.db(), &store, "FM", days, "2026-12-01", &people()).unwrap();
    assert_eq!(fm.number, "ORGFIN-SCS-FM-AY2627-001");
    assert_eq!(show(&mut a, "fm.pdf", fm.document_id), 1);
    let half = ("2026-08-10", "2026-10-31");
    let unchecked = statements::issue(a.db(), &store, "SCF", half, "2026-12-01", &people());
    show(&mut a, "scf-unchecked.pdf", unchecked.unwrap().document_id);

    // The same days again replace the paper.
    statements::issue(a.db(), &store, "SCF", days, "2026-12-02", &people()).unwrap();
    let all = statements::statements(a.db(), "2026-12-02").unwrap();
    let void: Vec<&str> = all
        .issued
        .iter()
        .filter(|i| i.voided)
        .map(|i| i.number.as_str())
        .collect();
    assert_eq!(void, [scf.number.as_str()]);
    let labels: Vec<&str> = all.periods.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["The semester", "Quarter 1", "Quarter 2"]);
}

#[test]
fn a_closed_semester_keeps_its_statement() {
    let mut a = books();
    let store = a.store.clone();
    busy(&mut a);
    let bank_now = a.cash_in("bank");
    let c = check(&a, "bank", "2026-12-18", bank_now);
    checks::save(a.db(), &c).unwrap();
    let before = statements::statement(a.db(), "2026-08-10", "2026-12-18").unwrap();
    let old = semesters::list(a.db()).unwrap()[0].id;
    let counts = ["cash_on_hand", "petty_cash"]
        .map(|k| Count {
            location_id: a.place(k),
            counted: a.cash_in(k),
            note: None,
        })
        .to_vec();
    let close = CloseInput {
        date: "2026-12-18".into(),
        by: BY.into(),
        counts,
        turnover: None,
        next: NextSemester {
            academic_year: AcademicYear {
                label: "2026-2027".into(),
                starts_on: "2026-08-01".into(),
                ends_on: Some("2027-07-31".into()),
            },
            semester: SemesterInput {
                term: "2".into(),
                starts_on: "2027-01-11".into(),
                ends_on: Some("2027-05-28".into()),
                enrollment_ends_on: None,
            },
            expected_members: Some(3),
            fees: vec![],
        },
    };
    semesters::close(a.conn.as_mut().unwrap(), &a.store, &close, |_| Ok(())).unwrap();
    a.s = orgfin_app::settings::settings(a.conn.as_ref().unwrap()).unwrap();

    // The new semester opens with what the old one left.
    let mf = a.fund("MF");
    let b = BankInput {
        fund_id: mf,
        ..bank(&a, "interest", "MF", 5_00, "2027-01-12")
    };
    checks::record_bank(a.db(), &b).unwrap();
    let s = statements::statement(a.db(), "2027-01-11", "2027-01-31").unwrap();
    agrees(&s);
    assert_eq!(s.cash.beginning, before.cash.ending);
    let left = s.funds.iter().find(|f| f.opening != 0).unwrap();
    assert_eq!(left.opening, before.cash.ending);

    // The old one still shows its own figures, now with the closing counts.
    semesters::view(a.db(), Some(old)).unwrap();
    let periods = statements::statements(a.db(), "2027-02-01")
        .unwrap()
        .periods;
    assert_eq!(periods[0].to, "2026-12-18");
    let s = statements::statement(a.db(), &periods[0].from, &periods[0].to).unwrap();
    agrees(&s);
    assert_eq!(s.cash.ending, before.cash.ending);
    assert_eq!(s.cash.difference, Some(0));
    let days = (periods[0].from.as_str(), periods[0].to.as_str());
    let doc = semesters::printing(a.db(), |c| {
        statements::issue(c, &store, "SCF", days, "2027-01-15", &people())
    })
    .unwrap();
    show(&mut a, "scf-closed.pdf", doc.document_id);
    assert!(checks::save(a.db(), &c).is_err());
}

#[test]
fn the_organization_moves_to_another_bank() {
    let mut a = books();
    let old = a.place("bank");
    let named = |name: &str, bank: &str, digits: &str| LocationInput {
        kind: "bank".into(),
        name: name.into(),
        bank_name: Some(bank.into()),
        account_ref: Some(digits.into()),
    };
    let new =
        settings::add_location(a.db(), &named("New Bank savings", "New Bank", "5678")).unwrap();

    // The old account gets its own name. Names stay unique, and a place never
    // changes its kind.
    refused(
        settings::edit_location(a.db(), old, &named("New Bank savings", "", "")),
        "already exists",
    );
    refused(
        settings::edit_location(a.db(), old, &named("Old", "Old Bank", "12345")),
        "last 4 digits",
    );
    let mut renamed = named(" Old Bank savings ", "Old Bank", "1234");
    renamed.kind = "cash_on_hand".into();
    settings::edit_location(a.db(), old, &renamed).unwrap();
    // Saving it with its own name is no clash.
    settings::edit_location(a.db(), old, &renamed).unwrap();
    let cash = a.place("cash_on_hand");
    let vault = LocationInput {
        kind: "cash_on_hand".into(),
        name: "Cash box".into(),
        bank_name: Some("no bank".into()),
        account_ref: None,
    };
    settings::edit_location(a.db(), cash, &vault).unwrap();
    refused(
        settings::edit_location(a.db(), 999, &vault),
        "does not exist",
    );
    let s = settings::settings(a.db()).unwrap();
    let place = |id| s.locations.iter().find(|l| l.id == id).unwrap();
    assert_eq!(
        (place(old).kind.as_str(), place(old).name.as_str()),
        ("bank", "Old Bank savings")
    );
    assert_eq!(
        (place(cash).name.as_str(), place(cash).bank_name.clone()),
        ("Cash box", None)
    );

    // Closing waits for the last centavo.
    refused(
        settings::close_account(a.db(), old, true),
        "still holds PHP 5,000.00",
    );
    refused(
        settings::close_account(a.db(), cash, true),
        "Only a bank account",
    );
    let funds = (a.balance("MF"), a.balance("SA"));
    let mut switch = TransferInput {
        from_location: old,
        to_location: new,
        amount: 5_000_00,
        date: "2026-10-05".into(),
        reference: Some("Slip 1".into()),
    };
    let moved = cash::transfer(a.db(), &switch).unwrap();
    settings::close_account(a.db(), old, true).unwrap();
    assert_eq!((a.balance("MF"), a.balance("SA")), funds);

    // It is no longer offered, and takes nothing, not even an undo.
    let s = settings::settings(a.db()).unwrap();
    assert!(s.locations.iter().all(|l| l.id != old));
    assert_eq!(s.closed_accounts.len(), 1);
    assert!(checks::checks(a.db())
        .unwrap()
        .places
        .iter()
        .all(|p| p.location_id != old));
    let mut into_old = switch.clone();
    (
        into_old.from_location,
        into_old.to_location,
        into_old.amount,
    ) = (cash, old, 1_00);
    refused(
        cash::transfer(a.db(), &into_old),
        "Old Bank savings is closed. Reopen it",
    );
    refused(
        cash::reverse(a.db(), moved, "2026-10-06", "typo", BY),
        "is closed",
    );
    let mut interest = bank(&a, "interest", "INCOME", 1_00, "2026-10-06");
    interest.location_id = old;
    refused(checks::record_bank(a.db(), &interest), "is closed");

    // The report for the month still shows it, and still agrees.
    let f = statements::statement(a.db(), "2026-10-01", "2026-10-31")
        .unwrap()
        .cash;
    let row = |name: &str| {
        let p = f.places.iter().find(|p| p.name == name).unwrap();
        (p.beginning, p.ending)
    };
    assert_eq!(row("Old Bank savings"), (5_000_00, 0));
    assert_eq!(row("New Bank savings"), (0, 5_000_00));
    assert_eq!(
        (f.beginning, f.received, f.paid, f.ending),
        (7_000_00, 0, 0, 7_000_00)
    );

    // Reopened, it works as before.
    settings::close_account(a.db(), old, false).unwrap();
    cash::transfer(a.db(), &into_old).unwrap();
    switch.amount = 1_00;
    cash::transfer(a.db(), &switch).unwrap();
    settings::close_account(a.db(), old, true).unwrap();
}

/// The report for the funds and the statement of cash flows agree on what an
/// undone bank entry did: nothing.
#[test]
fn an_undone_bank_entry_is_neither_received_nor_spent() {
    let mut a = books();
    let sums = |a: &mut App, from: &str, to: &str| {
        let s = statements::statement(a.db(), from, to).unwrap();
        agrees(&s);
        let received: i64 = s.funds.iter().map(|f| f.received).sum();
        let spent: i64 = s.funds.iter().map(|f| f.spent).sum();
        ((received, spent), (s.cash.received, s.cash.paid))
    };
    for (kind, standing) in [("charge", (0, 50_00)), ("interest", (50_00, 0))] {
        let b = bank(&a, kind, "MF", 50_00, "2026-09-05");
        checks::record_bank(a.db(), &b).unwrap();
        let got = sums(&mut a, "2026-09-01", "2026-10-31");
        assert_eq!(got, (standing, standing), "{kind}");
        let e = cash::journal(a.db()).unwrap().remove(0);
        cash::reverse(a.db(), e.id, "2026-10-06", "typo", BY).unwrap();
        let got = sums(&mut a, "2026-09-01", "2026-10-31");
        assert_eq!(got, ((0, 0), (0, 0)), "{kind} undone");
        // Undone in a later period, it is taken off what it was.
        let (received, spent) = standing;
        let (funds, _) = sums(&mut a, "2026-10-01", "2026-10-31");
        assert_eq!(funds, (-received, -spent), "{kind} undone later");
        // The next one starts with clean days.
        a = books();
    }
}

#[test]
fn a_paper_is_never_void_before_its_own_date() {
    let mut a = books();
    let store = a.store.clone();
    let days = ("2026-08-10", "2026-10-31");
    let old = statements::issue(a.db(), &store, "SCF", days, "2026-12-05", &people()).unwrap();
    statements::issue(a.db(), &store, "SCF", days, "2026-12-01", &people()).unwrap();
    let voided: String = a
        .db()
        .query_row(
            "SELECT voided_on FROM document WHERE id = ?1",
            [old.document_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(voided, "2026-12-05");
}

/// Budgets, petty cash, the development plan and transfers between funds all
/// need a resolution of the school year.
#[test]
fn a_resolution_of_another_school_year_is_refused() {
    let mut a = books();
    a.db()
        .execute_batch(
            "INSERT INTO academic_year (id, code, label, starts_on, ends_on)
                VALUES (90, '2526', '2025-2026', '2025-08-01', '2026-07-31');
             INSERT INTO resolution (id, academic_year_id, number, title, adopted_on)
                VALUES (90, 90, '31', 'Sample', '2026-05-01');",
        )
        .unwrap();
    let day = "2026-10-05";
    let (mf, sa) = (a.fund("MF"), a.fund("SA"));
    let share = |fund_id| Share {
        fund_id,
        amount: 100_00,
    };
    let details = |name: &str| ProjectInput {
        name: name.into(),
        proposal_no: None,
        proponent_name: None,
        proponent_position: None,
        starts_on: None,
        ends_on: None,
    };
    let project = resolutions::create_project(a.db(), &details("Quiz Night")).unwrap();
    let item = plan::ItemInput {
        id: None,
        committee: None,
        details: details("Sample Camp"),
        lines: vec![LineInput {
            particulars: "Meals".into(),
            quantity_milli: None,
            unit_cost: None,
            amount: 100_00,
        }],
        contingency: false,
        shares: vec![share(mf)],
    };
    plan::save_item(a.db(), &item).unwrap();
    let this_year = resolution(&mut a, "31");
    for (res, fine) in [(90, false), (this_year, true)] {
        let transfer = FundTransferInput {
            resolution_id: res,
            date: day.into(),
            from: vec![share(mf)],
            to: vec![share(sa)],
        };
        let budget = AllocationInput {
            kind: "allocate".into(),
            date: day.into(),
            resolution_id: res,
            memo: None,
            lines: vec![AllocationLine {
                project_id: project,
                fund_id: mf,
                amount: 100_00,
            }],
        };
        let petty_cash = FundingInput {
            resolution_id: res,
            date: day.into(),
            funds: vec![share(sa)],
            from_location: Some(a.place("cash_on_hand")),
            reference: None,
        };
        let results = [
            (
                "transfer",
                cash::transfer_funds(a.db(), &transfer, true).map(drop),
            ),
            (
                "budget",
                resolutions::allocate(a.db(), &budget, true).map(drop),
            ),
            ("petty cash", petty::fund(a.db(), &petty_cash).map(drop)),
            ("plan", plan::adopt(a.db(), day, Some(res), true).map(drop)),
        ];
        let wrong: Vec<_> = results
            .iter()
            .filter(|(_, r)| match r {
                Ok(()) => !fine,
                Err(e) => fine || e.message != "Choose the resolution.",
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
