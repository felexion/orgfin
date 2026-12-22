// SPDX-License-Identifier: GPL-3.0-or-later
//! One treasurer's path through the alpha, from an empty folder to released
//! cash and a restored backup. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

use std::fs;

use orgfin_app::cash::{self, IncomeInput, OpeningInput, OpeningLine, Share, TransferInput};
use orgfin_app::documents::{self, InCharge};
use orgfin_app::expenses::{self, ExpenseInput, LineInput};
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationLine, ProjectInput, ResolutionInput,
};
use orgfin_app::settings::{self, *};
use orgfin_app::{backup, overview, AppError, Store};
use rusqlite::Connection;

const PASS: &str = "correct horse battery";

struct App {
    _dir: tempfile::TempDir,
    store: Store,
    conn: Option<Connection>,
    s: Settings,
}

impl App {
    fn db(&mut self) -> &mut Connection {
        self.conn.as_mut().unwrap()
    }
    fn fund(&self, code: &str) -> i64 {
        self.s.funds.iter().find(|f| f.code == code).unwrap().id
    }
    fn place(&self, kind: &str) -> i64 {
        self.s.locations.iter().find(|l| l.kind == kind).unwrap().id
    }
    fn balance(&mut self, code: &str) -> (i64, i64) {
        let id = self.fund(code);
        let o = overview::overview(self.db(), "2026-10-01").unwrap();
        let f = o.funds.iter().find(|f| f.id == id).unwrap();
        (f.cash, f.unallocated)
    }
    fn cash_in(&mut self, kind: &str) -> i64 {
        let id = self.place(kind);
        let o = overview::overview(self.db(), "2026-10-01").unwrap();
        o.locations.iter().find(|l| l.id == id).unwrap().balance
    }
}

fn setup_input() -> SetupInput {
    let officer = |role: &str, name: &str| Officer {
        role: role.into(),
        full_name: name.into(),
        printed_title: None,
    };
    let place = |kind: &str, name: &str, bank: Option<&str>| LocationInput {
        kind: kind.into(),
        name: name.into(),
        bank_name: bank.map(Into::into),
        account_ref: bank.map(|_| "1234".into()),
    };
    SetupInput {
        organization: Organization {
            name: "Junior Information Technology Society (sample)".into(),
            short_code: "JITS".into(),
            parent_unit: Some("Department of Samples".into()),
            institution: Some("Sample State University".into()),
            contact: Some("sample@example.org".into()),
            contingency_bp: 1000,
            receipt_due_days: 7,
            liquidation_due_days: 15,
        },
        academic_year: AcademicYear {
            label: "2026-2027".into(),
            starts_on: "2026-08-01".into(),
            ends_on: "2027-07-31".into(),
        },
        semester: SemesterInput {
            term: "1".into(),
            starts_on: "2026-08-10".into(),
            ends_on: "2026-12-18".into(),
            enrollment_ends_on: Some("2026-08-31".into()),
        },
        officers: vec![
            officer("treasurer", "Alex Sample"),
            officer("president", "Cris Example"),
            officer("adviser", "Prof. Eli Fixture"),
        ],
        funds: default_funds(),
        locations: vec![
            place("bank", "Savings account", Some("Sample Bank")),
            place("cash_on_hand", "Cash on Hand", None),
            place("petty_cash", "Petty Cash", None),
        ],
        page: PageSetup {
            paper: "a4".into(),
            half_page: false,
            margin_top_mm: 15,
            margin_bottom_mm: 15,
            margin_left_mm: 18,
            margin_right_mm: 18,
        },
    }
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let mut conn = store.open().unwrap();
    assert!(!settings::is_configured(&conn).unwrap());
    settings::setup(&mut conn, &setup_input()).unwrap();
    let s = settings::settings(&conn).unwrap();
    App {
        _dir: dir,
        store,
        conn: Some(conn),
        s,
    }
}

/// 100,000 in Previous Administration plus one semester's fees, in the bank.
fn open_books(a: &mut App) {
    let bank = a.place("bank");
    let lines = [
        ("PREV_ADMIN", 100_000_00),
        ("MF", 9_950_00),
        ("SA", 85_570_00),
        ("PP", 29_850_00),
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

fn refused<T: std::fmt::Debug>(r: Result<T, AppError>, needle: &str) {
    let e = r.expect_err("should be refused");
    assert_eq!(e.code, "rule", "{e}");
    assert!(e.message.contains(needle), "expected {needle:?} in: {e}");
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

/// Resolution 47: 11,421.00 plus 10% contingency from three funds.
fn res47(a: &mut App) -> ExpenseInput {
    let project_id = project(a, "Student Community Day");
    let res = resolution(a, "47", &[]);
    let shares = [("MF", 4_920_00), ("SA", 3_934_70), ("PP", 3_708_40)].map(|(f, amount)| Share {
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
        id: None,
        project_id,
        resolution_id: Some(res),
        payee_name: "Fin Proponent".into(),
        payee_position: Some("Councilor".into()),
        purpose: "Participation in the Student Community Day".into(),
        activity_starts_on: Some("2026-11-07".into()),
        activity_ends_on: Some("2026-11-07".into()),
        lines: vec![
            line("Delegate registration", 10, 450_00),
            line("Van rental", 1, 4_800_00),
            line("Meals", 10, 212_10),
        ],
        contingency: true,
        shares: shares.to_vec(),
    }
}

fn pages(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.matches("/Type/Page").count() - text.matches("/Type/Pages").count()
}

/// A plain colored PNG standing in for a logo or banner.
fn sample_png(path: &std::path::Path, w: u32, h: u32, color: [u8; 3]) {
    let mut e = png::Encoder::new(fs::File::create(path).unwrap(), w, h);
    e.set_color(png::ColorType::Rgb);
    let mut out = e.write_header().unwrap();
    out.write_image_data(&color.repeat((w * h) as usize))
        .unwrap();
}

/// Set ORGFIN_PDF_DIR to keep the rendered files for a look.
fn keep(name: &str, pdf: &[u8]) {
    assert!(pdf.starts_with(b"%PDF"));
    if let Ok(dir) = std::env::var("ORGFIN_PDF_DIR") {
        fs::write(std::path::Path::new(&dir).join(name), pdf).unwrap();
    }
}

#[test]
fn from_resolution_to_released_cash() {
    let mut a = app();
    open_books(&mut a);
    let input = res47(&mut a);
    assert_eq!(a.balance("MF"), (9_950_00, 5_030_00));
    let x = expenses::save_expense(a.db(), &input).unwrap();
    let e = expenses::get_expense(a.db(), x).unwrap();
    assert_eq!((e.stage.as_str(), e.total), ("approved", 12_563_10));
    assert_eq!(e.lines[3].particulars, "Contingency (10%)");
    assert_eq!(e.lines[3].amount, 1_142_10);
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
    assert_eq!(dv.number, "ORGFIN-JITS-DV-AY2627-001");
    let (_, path, pdf) = documents::document_pdf(a.db(), &store, dv.document_id).unwrap();
    assert!(path.unwrap().exists());
    assert_eq!(pages(&pdf), 1);
    keep("dv.pdf", &pdf);

    // Locked: no edit, no second DV, no release before signing.
    let edit = ExpenseInput {
        id: Some(x),
        ..input.clone()
    };
    refused(expenses::save_expense(a.db(), &edit), "locked");
    refused(
        documents::issue_dv(a.db(), &store, x, "2026-10-21", &ic),
        "already has a DV",
    );
    refused(expenses::release(a.db(), x, "2026-10-22"), "signed");
    expenses::mark_signed(a.db(), x, "2026-10-22").unwrap();

    // Nothing in Cash on Hand yet, so a release without a withdrawal fails.
    refused(
        expenses::release(a.db(), x, "2026-10-23"),
        "Cash on Hand is short by PHP 12,563.10",
    );
    let bank = a.place("bank");
    expenses::withdraw(a.db(), x, bank, "2026-11-03", "WS-000123").unwrap();
    assert_eq!(a.cash_in("cash_on_hand"), 12_563_10);
    refused(
        expenses::release(a.db(), x, "2026-11-02"),
        "can't be before",
    );
    expenses::release(a.db(), x, "2026-11-04").unwrap();
    assert_eq!(a.cash_in("cash_on_hand"), 0);
    assert_eq!(a.balance("MF"), (5_030_00, 5_030_00));
    assert_eq!(a.balance("SA").0, 81_635_30);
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
        [("MF", 9_950_00), ("SA", 3_000_00), ("PP", 29_850_00)].map(|(f, amount)| OpeningLine {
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
    let project_id = project(&mut a, "Student Community Day");
    let res = resolution(&mut a, "47", &[]);
    let sa = a.fund("SA");
    let alloc = AllocationInput {
        kind: "allocate".into(),
        date: "2026-10-20".into(),
        resolution_id: res,
        memo: None,
        lines: vec![AllocationLine {
            project_id,
            fund_id: sa,
            amount: 3_934_70,
        }],
    };
    let w = resolutions::allocate(a.db(), &alloc, false).unwrap();
    assert!(w[0].contains("PHP 934.70 more than its cash"), "{w:?}");
    assert!(
        resolutions::list_allocations(a.db()).unwrap().is_empty(),
        "a preview saves nothing"
    );
    resolutions::allocate(a.db(), &alloc, true).unwrap();

    let x = expenses::save_expense(
        a.db(),
        &ExpenseInput {
            id: None,
            project_id,
            resolution_id: Some(res),
            payee_name: "Fin Proponent".into(),
            payee_position: None,
            purpose: "Supplies".into(),
            activity_starts_on: None,
            activity_ends_on: None,
            lines: vec![LineInput {
                particulars: "Supplies".into(),
                quantity_milli: None,
                unit_cost: None,
                amount: 3_934_70,
            }],
            contingency: false,
            shares: vec![Share {
                fund_id: sa,
                amount: 3_934_70,
            }],
        },
    )
    .unwrap();
    let store = a.store.clone();
    refused(
        documents::issue_dv(a.db(), &store, x, "2026-10-21", &InCharge::default()),
        "Student Activities Fund holds PHP 3,000.00, short by PHP 934.70",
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
    let input = res47(&mut a);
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
    expenses::release(a.db(), x, "2026-11-04").unwrap();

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
    assert_eq!(a.balance("MF").0, 9_950_00);

    // The copy can be corrected, gets the next number, and points back.
    let fixed = ExpenseInput {
        id: Some(y),
        payee_name: "Gio Sponsor".into(),
        ..input
    };
    expenses::save_expense(a.db(), &fixed).unwrap();
    let dv2 = documents::issue_dv(a.db(), &store, y, "2026-11-05", &InCharge::default()).unwrap();
    assert_eq!(dv2.number, "ORGFIN-JITS-DV-AY2627-002");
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
    expenses::release(a.db(), y, "2026-11-06").unwrap();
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
        shares: [("MF", 25_00), ("SA", 215_00), ("PP", 400_00)]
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
    income.shares[2].amount = 410_00;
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
    assert!(o.reminders[0].contains("PHP 50.00"));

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
        (|i| i.organization.short_code = "jits".into(), "short code"),
        (|i| i.academic_year.label = "2026-2028".into(), "2026-2027"),
        (|i| i.semester.ends_on = "2026-02-30".into(), "valid date"),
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
        dv_pattern: "DV-{yyyy}".into(),
        dv_reset: "calendar_year".into(),
    };
    refused(settings::save_settings(a.db(), &input), "{seq}");
    input.dv_pattern = "DV-{seq:3}".into();
    refused(settings::save_settings(a.db(), &input), "{yyyy}");
    input.dv_pattern = "DV-{yyyy}-{seq:3}".into();
    settings::save_settings(a.db(), &input).unwrap();
}

#[test]
fn backup_and_restore_round_trip() {
    let mut a = app();
    open_books(&mut a);
    let input = res47(&mut a);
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
    assert_eq!(expenses::get_expense(c, x).unwrap().total, 12_563_10);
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

#[test]
fn documents_render_on_every_paper() {
    let mut a = app();
    open_books(&mut a);
    let input = res47(&mut a);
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
            dv_pattern: a.s.dv_pattern.clone(),
            dv_reset: a.s.dv_reset.clone(),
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
        dv_pattern: a.s.dv_pattern.clone(),
        dv_reset: a.s.dv_reset.clone(),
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
