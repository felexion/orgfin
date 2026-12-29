// SPDX-License-Identifier: GPL-3.0-or-later
//! One treasurer's path through the alpha, from an empty folder to released
//! cash and a restored backup. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use std::fs;

use common::*;
use orgfin_app::cash::{self, IncomeInput, OpeningInput, OpeningLine, Share, TransferInput};
use orgfin_app::documents::{self, InCharge};
use orgfin_app::expenses::{self, ExpenseInput, LineInput};
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationLine, ProjectInput, ResolutionInput,
};
use orgfin_app::settings::{self, *};
use orgfin_app::{backup, overview, Store};

/// 100,000 in Previous Administration plus one semester's fees, in the bank.
fn open_books(a: &mut App) {
    let bank = a.place("bank");
    let lines = [
        ("PREV_ADMIN", 100_000_00),
        ("MF", 10_800_00),
        ("SA", 73_800_00),
        ("PP", 28_800_00),
    ]
    .map(|(f, amount)| OpeningLine {
        fund_id: a.fund(f),
        location_id: bank,
        amount,
    });
    let input = OpeningInput {
        date: "2026-08-10".into(),
        lines: lines.to_vec(),
    };
    cash::opening_balances(a.db(), &input).unwrap();
}

fn resolution(a: &mut App, number: &str, authorized: &[&str]) -> i64 {
    let authorized_funds = authorized.iter().map(|c| a.fund(c)).collect();
    resolutions::save_resolution(
        a.db(),
        &ResolutionInput {
            id: None,
            number: number.into(),
            title: format!("Sample Resolution {number}"),
            adopted_on: "2026-10-20".into(),
            sponsor_name: Some("Fin Proponent".into()),
            sponsor_position: Some("Councilor".into()),
            notes: None,
            authorized_funds,
        },
    )
    .unwrap()
}

fn project(a: &mut App, name: &str) -> i64 {
    resolutions::create_project(
        a.db(),
        &ProjectInput {
            name: name.into(),
            proposal_no: Some("PRJ-09-SAMPLE".into()),
            proponent_name: Some("Fin Proponent".into()),
            proponent_position: Some("Councilor".into()),
            starts_on: Some("2026-11-07".into()),
            ends_on: Some("2026-11-07".into()),
        },
    )
    .unwrap()
}

fn line(text: &str, qty: i64, unit: i64) -> LineInput {
    LineInput {
        particulars: text.into(),
        quantity_milli: Some(qty * 1000),
        unit_cost: Some(unit),
        amount: qty * unit,
    }
}

/// Resolution 21: 8,438.00 plus 10% contingency from three funds.
fn multi_fund(a: &mut App) -> ExpenseInput {
    let project_id = project(a, "Sample Tech Day");
    let res = resolution(a, "21", &[]);
    let shares = [("MF", 3_150_00), ("SA", 3_415_30), ("PP", 2_716_50)].map(|(f, amount)| Share {
        fund_id: a.fund(f),
        amount,
    });
    let warnings = resolutions::allocate(
        a.db(),
        &AllocationInput {
            kind: "allocate".into(),
            date: "2026-10-20".into(),
            resolution_id: res,
            memo: None,
            lines: shares
                .iter()
                .map(|s| AllocationLine {
                    project_id,
                    fund_id: s.fund_id,
                    amount: s.amount,
                })
                .collect(),
        },
        true,
    )
    .unwrap();
    assert!(warnings.is_empty());
    ExpenseInput {
        kind: "standard".into(),
        parent_id: None,
        receipts: vec![],
        id: None,
        project_id,
        resolution_id: Some(res),
        payee_name: "Fin Proponent".into(),
        payee_position: Some("Councilor".into()),
        other_proponents: None,
        purpose: "Participation in the Sample Tech Day".into(),
        activity_starts_on: Some("2026-11-07".into()),
        activity_ends_on: Some("2026-11-07".into()),
        lines: vec![
            line("Delegate registration", 8, 380_00),
            line("Van rental", 1, 3_900_00),
            line("Meals", 8, 187_25),
        ],
        contingency: true,
        shares: shares.to_vec(),
    }
}

#[test]
fn from_resolution_to_released_cash() {
    let mut a = app();
    open_books(&mut a);
    let input = multi_fund(&mut a);
    assert_eq!(a.balance("MF"), (10_800_00, 7_650_00));
    let x = expenses::save_expense(a.db(), &input).unwrap();
    let e = expenses::get_expense(a.db(), x).unwrap();
    assert_eq!((e.stage.as_str(), e.total), ("approved", 9_281_80));
    assert_eq!(e.lines[3].particulars, "Contingency (10%)");
    assert_eq!(e.lines[3].amount, 843_80);
    assert!(
        e.readiness.blocks.is_empty() && e.readiness.warnings.is_empty(),
        "{:?}",
        e.readiness
    );

    let store = a.store.clone();
    let ic = InCharge::default();
    refused(
        documents::issue_dv(a.db(), &store, x, "2026-10-19", &ic),
        "can't be before",
    );
    let dv = documents::issue_dv(a.db(), &store, x, "2026-10-21", &ic).unwrap();
    assert_eq!(dv.number, "ORGFIN-SCS-DV-AY2627-001");
    let (_, path, pdf) = documents::document_pdf(a.db(), &store, dv.document_id).unwrap();
    assert!(path.unwrap().exists());
    assert_eq!(pages(&pdf), 1);
    keep("dv.pdf", &pdf);

    // Locked: no edit, no second DV, no release before signing.
    let edit = ExpenseInput {
        kind: "standard".into(),
        parent_id: None,
        receipts: vec![],
        id: Some(x),
        ..input.clone()
    };
    refused(expenses::save_expense(a.db(), &edit), "locked");
    refused(
        documents::issue_dv(a.db(), &store, x, "2026-10-21", &ic),
        "already has a DV",
    );
    refused(
        expenses::release(a.db(), &store, x, "2026-10-22", &InCharge::default()),
        "signed",
    );
    expenses::mark_signed(a.db(), x, "2026-10-22").unwrap();

    // Nothing in Cash on Hand yet, so a release without a withdrawal fails.
    refused(
        expenses::release(a.db(), &store, x, "2026-10-23", &InCharge::default()),
        "Cash on Hand is short by PHP 9,281.80",
    );
    let bank = a.place("bank");
    expenses::withdraw(a.db(), x, bank, "2026-11-03", "WS-000123").unwrap();
    assert_eq!(a.cash_in("cash_on_hand"), 9_281_80);
    refused(
        expenses::release(a.db(), &store, x, "2026-11-02", &InCharge::default()),
        "can't be before",
    );
    expenses::release(a.db(), &store, x, "2026-11-04", &InCharge::default()).unwrap();
    assert_eq!(a.cash_in("cash_on_hand"), 0);
    assert_eq!(a.balance("MF"), (7_650_00, 7_650_00));
    assert_eq!(a.balance("SA").0, 70_384_70);
    assert_eq!(expenses::get_expense(a.db(), x).unwrap().stage, "released");
    // The journal shows it, and its entries are undone only by cancelling.
    let j = cash::journal(a.db()).unwrap();
    assert_eq!(j[0].kind, "disbursement");
    assert_eq!(j[0].lines.len(), 3);
    assert!(!j[0].reversible);
    refused(
        cash::reverse(a.db(), j[0].id, "2026-11-05", "mistake", "Alex Sample"),
        "Cancel the expense",
    );
}

#[test]
fn dv_is_blocked_when_a_fund_is_short() {
    let mut a = app();
    let bank = a.place("bank");
    let lines =
        [("MF", 10_800_00), ("SA", 3_000_00), ("PP", 28_800_00)].map(|(f, amount)| OpeningLine {
            fund_id: a.fund(f),
            location_id: bank,
            amount,
        });
    cash::opening_balances(
        a.db(),
        &OpeningInput {
            date: "2026-08-10".into(),
            lines: lines.to_vec(),
        },
    )
    .unwrap();
    // Allocating beyond the fund's cash warns, as the body adopted it.
    let project_id = project(&mut a, "Sample Tech Day");
    let res = resolution(&mut a, "21", &[]);
    let sa = a.fund("SA");
    let alloc = AllocationInput {
        kind: "allocate".into(),
        date: "2026-10-20".into(),
        resolution_id: res,
        memo: None,
        lines: vec![AllocationLine {
            project_id,
            fund_id: sa,
            amount: 3_415_30,
        }],
    };
    let w = resolutions::allocate(a.db(), &alloc, false).unwrap();
    assert!(w[0].contains("PHP 415.30 more than its cash"), "{w:?}");
    assert!(
        resolutions::list_allocations(a.db()).unwrap().is_empty(),
        "a preview saves nothing"
    );
    resolutions::allocate(a.db(), &alloc, true).unwrap();

    let x = expenses::save_expense(
        a.db(),
        &ExpenseInput {
            kind: "standard".into(),
            parent_id: None,
            receipts: vec![],
            id: None,
            project_id,
            resolution_id: Some(res),
            payee_name: "Fin Proponent".into(),
            payee_position: None,
            other_proponents: None,
            purpose: "Supplies".into(),
            activity_starts_on: None,
            activity_ends_on: None,
            lines: vec![LineInput {
                particulars: "Supplies".into(),
                quantity_milli: None,
                unit_cost: None,
                amount: 3_415_30,
            }],
            contingency: false,
            shares: vec![Share {
                fund_id: sa,
                amount: 3_415_30,
            }],
        },
    )
    .unwrap();
    let store = a.store.clone();
    refused(
        documents::issue_dv(a.db(), &store, x, "2026-10-21", &InCharge::default()),
        "Student Activities Fund holds PHP 3,000.00, short by PHP 415.30",
    );
    // The refusal used up no number.
    let used: i64 = a
        .db()
        .query_row("SELECT COUNT(*) FROM doc_sequence", [], |r| r.get(0))
        .unwrap();
    assert_eq!(used, 0);
}

#[test]
fn a_restricted_fund_needs_an_authorizing_resolution() {
    let mut a = app();
    open_books(&mut a);
    let project_id = project(&mut a, "Semestral Planning");
    let plain = resolution(&mut a, "4", &[]);
    let fund_id = a.fund("PREV_ADMIN");
    let mut alloc = AllocationInput {
        kind: "allocate".into(),
        date: "2026-10-21".into(),
        resolution_id: plain,
        memo: None,
        lines: vec![AllocationLine {
            project_id,
            fund_id,
            amount: 5_401_00,
        }],
    };
    refused(resolutions::allocate(a.db(), &alloc, true), "restricted");
    alloc.resolution_id = resolution(&mut a, "5", &["PREV_ADMIN"]);
    resolutions::allocate(a.db(), &alloc, true).unwrap();
    assert_eq!(a.balance("PREV_ADMIN").1, 94_599_00);
    // Returning more than is left is refused; returning all of it is not.
    let mut back = AllocationInput {
        kind: "reallocate".into(),
        ..alloc.clone()
    };
    back.lines[0].amount = 5_401_01;
    refused(
        resolutions::allocate(a.db(), &back, true),
        "has only PHP 5,401.00",
    );
    back.lines[0].amount = 5_401_00;
    resolutions::allocate(a.db(), &back, true).unwrap();
    assert_eq!(a.balance("PREV_ADMIN").1, 100_000_00);
    // A mistyped entry is undone by its mirror, once.
    let last = resolutions::list_allocations(a.db()).unwrap()[0].id;
    resolutions::reverse_allocation(a.db(), last, "2026-10-22", "wrong project").unwrap();
    assert_eq!(a.balance("PREV_ADMIN").1, 94_599_00);
    refused(
        resolutions::reverse_allocation(a.db(), last, "2026-10-22", "again"),
        "already undone",
    );
}

#[test]
fn cancel_and_redo_a_released_dv() {
    let mut a = app();
    open_books(&mut a);
    let input = multi_fund(&mut a);
    let store = a.store.clone();
    let x = expenses::save_expense(a.db(), &input).unwrap();
    let ic = InCharge {
        treasurer: Some("Bea Placeholder".into()),
        ..Default::default()
    };
    let dv = documents::issue_dv(a.db(), &store, x, "2026-10-21", &ic).unwrap();
    expenses::mark_signed(a.db(), x, "2026-10-22").unwrap();
    let bank = a.place("bank");
    expenses::withdraw(a.db(), x, bank, "2026-11-03", "WS-1").unwrap();
    expenses::release(a.db(), &store, x, "2026-11-04", &InCharge::default()).unwrap();

    refused(
        expenses::cancel(a.db(), x, "2026-11-05", " ", "Alex Sample", true),
        "reason",
    );
    let y = expenses::cancel(a.db(), x, "2026-11-05", "wrong payee", "Alex Sample", true)
        .unwrap()
        .unwrap();
    let old = expenses::get_expense(a.db(), x).unwrap();
    assert_eq!(old.stage, "cancelled");
    assert_eq!(old.replaced_by, Some(y));
    assert_eq!(a.balance("MF").0, 10_800_00);

    // The copy can be corrected, gets the next number, and points back.
    let fixed = ExpenseInput {
        kind: "standard".into(),
        parent_id: None,
        receipts: vec![],
        id: Some(y),
        payee_name: "Gio Sponsor".into(),
        ..input
    };
    expenses::save_expense(a.db(), &fixed).unwrap();
    let dv2 = documents::issue_dv(a.db(), &store, y, "2026-11-05", &InCharge::default()).unwrap();
    assert_eq!(dv2.number, "ORGFIN-SCS-DV-AY2627-002");
    let replaces: Option<i64> = a
        .db()
        .query_row(
            "SELECT replaces_document_id FROM document WHERE id = ?1",
            [dv2.document_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(replaces, Some(dv.document_id));
    // The cash withdrawn for the first DV covers the second.
    expenses::mark_signed(a.db(), y, "2026-11-05").unwrap();
    expenses::release(a.db(), &store, y, "2026-11-06", &InCharge::default()).unwrap();
    assert_eq!(a.cash_in("cash_on_hand"), 0);
}

#[test]
fn income_deposits_and_undo() {
    let mut a = app();
    let cash_id = a.place("cash_on_hand");
    let bank = a.place("bank");
    let mut income = IncomeInput {
        category_id: a.s.categories[0].id,
        location_id: cash_id,
        amount: 650_00,
        date: "2026-08-12".into(),
        reference: "0001".into(),
        receipt_no: None,
        payer: None,
        shares: [("MF", 30_00), ("SA", 205_00), ("PP", 405_00)]
            .map(|(f, amount)| Share {
                fund_id: a.fund(f),
                amount,
            })
            .to_vec(),
    };
    refused(
        cash::record_income(a.db(), &income),
        "adds up to PHP 640.00, not PHP 650.00",
    );
    income.shares[2].amount = 415_00;
    let entry = cash::record_income(a.db(), &income).unwrap();
    let mut t = TransferInput {
        from_location: cash_id,
        to_location: bank,
        amount: 700_00,
        date: "2026-08-13".into(),
        reference: Some("DEP-1".into()),
    };
    refused(
        cash::transfer(a.db(), &t),
        "Cash on Hand is short by PHP 50.00",
    );
    t.amount = 600_00;
    let dep = cash::transfer(a.db(), &t).unwrap();
    assert_eq!(
        (a.cash_in("cash_on_hand"), a.cash_in("bank")),
        (50_00, 600_00)
    );
    // Enrollment ended Aug 31: what is left should be deposited.
    let o = overview::overview(a.db(), "2026-09-01").unwrap();
    assert!(o.reminders[0].text.contains("PHP 50.00"));

    // Undoing the income now would overdraw Cash on Hand.
    refused(
        cash::reverse(a.db(), entry, "2026-08-14", "typo", "Alex Sample"),
        "Cash on Hand is short",
    );
    cash::reverse(a.db(), dep, "2026-08-14", "typo", "Alex Sample").unwrap();
    cash::reverse(a.db(), entry, "2026-08-14", "typo", "Alex Sample").unwrap();
    assert_eq!(a.balance("MF").0, 0);
    refused(
        cash::reverse(a.db(), entry, "2026-08-14", "typo", "Alex Sample"),
        "already reversed",
    );
}

#[test]
fn setup_refuses_bad_input_and_saves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = Store::new(dir.path()).open().unwrap();
    type Edit = fn(&mut SetupInput);
    let cases: [(Edit, &str); 7] = [
        (|i| i.organization.short_code = "scs".into(), "short code"),
        (|i| i.academic_year.label = "2026-2028".into(), "2026-2027"),
        (
            |i| i.semester.ends_on = Some("2026-02-30".into()),
            "valid date",
        ),
        (|i| i.officers.truncate(1), "president"),
        (|i| i.locations.remove(1).name.clear(), "Cash on Hand"),
        (
            |i| i.locations[0].account_ref = Some("0012345678".into()),
            "last 4",
        ),
        (|i| i.page.margin_left_mm = 95, "margins"),
    ];
    for (edit, needle) in cases {
        let mut input = setup_input();
        edit(&mut input);
        refused(settings::setup(&mut conn, &input), needle);
        assert!(!settings::is_configured(&conn).unwrap());
    }
    settings::setup(&mut conn, &setup_input()).unwrap();
    refused(settings::setup(&mut conn, &setup_input()), "already set up");
}

#[test]
fn numbering_pattern_must_stay_unique() {
    let mut a = app();
    let s = &a.s;
    let mut input = SettingsInput {
        organization: s.organization.clone(),
        officers: vec![],
        page: s.page.clone(),
        number_pattern: "{doc}-{yyyy}".into(),
        number_reset: "calendar_year".into(),
    };
    refused(settings::save_settings(a.db(), &input), "{seq}");
    input.number_pattern = "{doc}-{seq:3}".into();
    refused(settings::save_settings(a.db(), &input), "{yyyy}");
    input.number_pattern = "DV-{yyyy}-{seq:3}".into();
    refused(settings::save_settings(a.db(), &input), "{doc}");
    input.number_pattern = "{doc}-{yyyy}-{seq:3}".into();
    settings::save_settings(a.db(), &input).unwrap();
}

#[test]
fn backup_and_restore_round_trip() {
    let mut a = app();
    open_books(&mut a);
    let input = multi_fund(&mut a);
    let store = a.store.clone();
    let x = expenses::save_expense(a.db(), &input).unwrap();
    let dv = documents::issue_dv(a.db(), &store, x, "2026-10-21", &InCharge::default()).unwrap();

    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("copy.orgfin");
    backup::create(a.db(), &store, PASS, "manual", &file).unwrap();
    let raw = fs::read(&file).unwrap();
    assert!(raw.starts_with(b"age-encryption.org/v1"));
    assert!(!raw.windows(10).any(|w| w == b"Sample Sta"));
    assert!(backup::status(a.db(), &store)
        .unwrap()
        .last_backup_at
        .is_some());

    // Later work, then a restore on this machine: the later work is gone from
    // the books but kept in the safety backup.
    expenses::mark_signed(a.db(), x, "2026-10-22").unwrap();
    refused(
        backup::restore(&mut a.conn, &store, &file, "wrong passphrase", None),
        "passphrase",
    );
    assert_eq!(expenses::get_expense(a.db(), x).unwrap().stage, "dv_signed");
    let r = backup::restore(&mut a.conn, &store, &file, PASS, Some("another passphrase")).unwrap();
    assert_eq!(expenses::get_expense(a.db(), x).unwrap().stage, "dv_issued");
    let safety = r.safety_backup.unwrap();
    backup::restore(&mut a.conn, &store, &safety, "another passphrase", None).unwrap();
    assert_eq!(expenses::get_expense(a.db(), x).unwrap().stage, "dv_signed");

    // On a new machine, with nothing set up.
    let dir = tempfile::tempdir().unwrap();
    let fresh = Store::new(dir.path());
    let mut conn = Some(fresh.open().unwrap());
    let r = backup::restore(&mut conn, &fresh, &file, PASS, None).unwrap();
    assert!(r.safety_backup.is_none());
    let c = conn.as_mut().unwrap();
    assert_eq!(expenses::get_expense(c, x).unwrap().total, 9_281_80);
    let (_, path, _) = documents::document_pdf(c, &fresh, dv.document_id).unwrap();
    assert!(path.is_some(), "the issued PDF came along");

    // Books too damaged to open: a restore replaces them, stale log included,
    // and keeps the damaged files.
    drop(conn.take());
    fs::write(fresh.database(), b"damaged").unwrap();
    fs::write(fresh.dir.join("orgfin.sqlite-wal"), b"stale log").unwrap();
    assert!(fresh.open().is_err());
    let r = backup::restore(&mut conn, &fresh, &file, PASS, None).unwrap();
    assert_eq!(fs::read(r.safety_backup.unwrap()).unwrap(), b"damaged");
    assert_eq!(
        expenses::get_expense(conn.as_mut().unwrap(), x)
            .unwrap()
            .stage,
        "dv_issued"
    );

    // A truncated file is refused and changes nothing.
    fs::write(&file, &raw[..raw.len() - 100]).unwrap();
    refused(
        backup::restore(&mut conn, &fresh, &file, PASS, None),
        "damaged",
    );
    assert!(settings::is_configured(conn.as_ref().unwrap()).unwrap());
}

/// The computer stopped after a restore set the books aside and before it put
/// the others in their place.
#[test]
fn an_interrupted_restore_gives_the_books_back() {
    let mut a = app();
    open_books(&mut a);
    let store = a.store.clone();
    drop(a.conn.take());
    let aside = store.dir.join("orgfin.previous.sqlite");
    fs::rename(store.database(), &aside).unwrap();
    a.conn = Some(backup::open_with_migration_backup(&store, Some(PASS)).unwrap());
    assert_eq!(a.cash_in("bank"), 213_400_00);
    assert!(!aside.exists());

    // Books that are in place are never replaced by older ones left aside.
    drop(a.conn.take());
    fs::write(&aside, b"older").unwrap();
    a.conn = Some(backup::open_with_migration_backup(&store, Some(PASS)).unwrap());
    assert!(settings::is_configured(a.db()).unwrap());
}

#[test]
fn the_overview_asks_for_backups() {
    let mut a = app();
    let store = a.store.clone();
    let asks = |a: &mut App, days: i64| -> Vec<String> {
        let day = (chrono::Local::now() + chrono::Duration::days(days)).format("%Y-%m-%d");
        overview::overview(a.db(), &day.to_string())
            .unwrap()
            .reminders
            .into_iter()
            .filter(|r| r.page == "backup")
            .map(|r| r.text)
            .collect()
    };
    assert!(asks(&mut a, 13).is_empty());
    assert!(asks(&mut a, 14)[0].contains("not saved a backup yet"));

    // An automatic backup stays on this computer, so it doesn't count.
    backup::create_automatic(a.db(), &store, PASS, "session-end").unwrap();
    assert_eq!(asks(&mut a, 14).len(), 1);
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("copy.orgfin");
    backup::create(a.db(), &store, PASS, "manual", &file).unwrap();
    assert!(asks(&mut a, 60).is_empty(), "nothing new to back up");
    open_books(&mut a);
    assert!(asks(&mut a, 13).is_empty());
    assert!(asks(&mut a, 14)[0].contains("The last backup you saved was on"));

    // Files near the limit bring a warning, and over it no backup is made that
    // could not be restored.
    let grow = |a: &mut App, name: &str, bytes: i64| {
        a.db()
            .execute(
                "INSERT INTO attachment (sha256, file_name, mime, size_bytes, rel_path, created_at)
                 VALUES (?1, 'scan.pdf', 'application/pdf', ?2, ?1, '2026-10-01T00:00:00Z')",
                rusqlite::params![name.repeat(64), bytes],
            )
            .unwrap();
    };
    grow(&mut a, "a", 1_200_000_000);
    assert!(asks(&mut a, 0)[0].contains("1.1 GB"));
    grow(&mut a, "b", 1_200_000_000);
    refused(
        backup::create(a.db(), &store, PASS, "manual", &out.path().join("big")),
        "more than a backup can hold",
    );
    assert!(!out.path().join("big").exists());
}

#[test]
fn documents_render_on_every_paper() {
    let mut a = app();
    open_books(&mut a);
    let input = multi_fund(&mut a);
    let store = a.store.clone();
    let x = expenses::save_expense(a.db(), &input).unwrap();
    for paper in ["a4", "letter", "long"] {
        let page = PageSetup {
            paper: paper.into(),
            ..a.s.page.clone()
        };
        let s = SettingsInput {
            organization: a.s.organization.clone(),
            officers: vec![],
            page,
            number_pattern: a.s.number_pattern.clone(),
            number_reset: a.s.number_reset.clone(),
        };
        settings::save_settings(a.db(), &s).unwrap();
        let pdf =
            documents::preview_dv(a.db(), &store, x, "2026-10-21", &InCharge::default()).unwrap();
        keep(&format!("draft-{paper}.pdf"), &pdf);
        assert_eq!(pages(&pdf), 1, "{paper}");
    }
    // Uploaded images, then a half page.
    let dir = tempfile::tempdir().unwrap();
    for (slot, w, h, color) in [
        ("logo", 200, 200, [30, 90, 160]),
        ("header", 1600, 200, [200, 220, 240]),
        ("footer", 1600, 80, [240, 220, 200]),
        ("background", 400, 400, [248, 248, 240]),
    ] {
        let path = dir.path().join(format!("{slot}.png"));
        sample_png(&path, w, h, color);
        settings::set_image(a.db(), &store, slot, Some(&path)).unwrap();
        let pdf =
            documents::preview_dv(a.db(), &store, x, "2026-10-21", &InCharge::default()).unwrap();
        keep(&format!("draft-image-{slot}.pdf"), &pdf);
        assert_eq!(pages(&pdf), 1, "{slot}");
    }
    fs::write(dir.path().join("fake.png"), b"not an image").unwrap();
    assert!(
        settings::set_image(a.db(), &store, "logo", Some(&dir.path().join("fake.png"))).is_err()
    );
    let half = SettingsInput {
        organization: a.s.organization.clone(),
        officers: vec![],
        page: PageSetup {
            half_page: true,
            margin_top_mm: 8,
            margin_bottom_mm: 8,
            ..a.s.page.clone()
        },
        number_pattern: a.s.number_pattern.clone(),
        number_reset: a.s.number_reset.clone(),
    };
    settings::save_settings(a.db(), &half).unwrap();
    for slot in ["header", "footer", "background"] {
        settings::set_image(a.db(), &store, slot, None).unwrap();
    }
    let pdf = documents::preview_dv(a.db(), &store, x, "2026-10-21", &InCharge::default()).unwrap();
    keep("draft-half.pdf", &pdf);

    let sheet =
        backup::recovery_sheet(a.db(), "ABCD-EFGH-JKLM-NPQR-STUV-WXYZ", "2026-12-22").unwrap();
    keep("recovery.pdf", &sheet);
    assert_eq!(pages(&sheet), 1);
}
