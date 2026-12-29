// SPDX-License-Identifier: GPL-3.0-or-later
//! An organization to test with. All people are invented.

// Each test file uses its own part of this.
#![allow(dead_code, clippy::inconsistent_digit_grouping)]

use std::fs;

use orgfin_app::liquidation::{self, ItemInput, PaperInput, ReceiptInput};
use orgfin_app::settings::{self, *};
use orgfin_app::{overview, AppError, Store};
use rusqlite::Connection;

pub const PASS: &str = "correct horse battery";

pub struct App {
    _dir: tempfile::TempDir,
    pub store: Store,
    pub conn: Option<Connection>,
    pub s: Settings,
}

impl App {
    pub fn db(&mut self) -> &mut Connection {
        self.conn.as_mut().unwrap()
    }
    pub fn fund(&self, code: &str) -> i64 {
        self.s.funds.iter().find(|f| f.code == code).unwrap().id
    }
    pub fn place(&self, kind: &str) -> i64 {
        self.s.locations.iter().find(|l| l.kind == kind).unwrap().id
    }
    pub fn balance(&mut self, code: &str) -> (i64, i64) {
        let id = self.fund(code);
        let o = overview::overview(self.db(), "2026-10-01").unwrap();
        let f = o.funds.iter().find(|f| f.id == id).unwrap();
        (f.cash, f.unallocated)
    }
    pub fn cash_in(&mut self, kind: &str) -> i64 {
        let id = self.place(kind);
        let o = overview::overview(self.db(), "2026-10-01").unwrap();
        o.locations.iter().find(|l| l.id == id).unwrap().balance
    }
}

pub fn setup_input() -> SetupInput {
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
            name: "Sample Computing Society".into(),
            short_code: "SCS".into(),
            parent_unit: Some("Department of Samples".into()),
            institution: Some("Sample State University".into()),
            contact: Some("sample@example.org".into()),
            contingency_bp: 1000,
            receipt_due_days: 7,
            liquidation_due_days: 15,
            privacy_contact: None,
            retention_years: None,
        },
        courses: vec![],
        academic_year: AcademicYear {
            label: "2026-2027".into(),
            starts_on: "2026-08-01".into(),
            ends_on: Some("2027-07-31".into()),
        },
        semester: SemesterInput {
            term: "1".into(),
            starts_on: "2026-08-10".into(),
            ends_on: Some("2026-12-18".into()),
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

pub fn app() -> App {
    app_with(&setup_input())
}

pub fn app_with(input: &SetupInput) -> App {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let mut conn = store.open().unwrap();
    assert!(!settings::is_configured(&conn).unwrap());
    settings::setup(&mut conn, input).unwrap();
    let s = settings::settings(&conn).unwrap();
    App {
        _dir: dir,
        store,
        conn: Some(conn),
        s,
    }
}

pub fn refused<T: std::fmt::Debug>(r: Result<T, AppError>, needle: &str) {
    let e = r.expect_err("should be refused");
    assert_eq!(e.code, "rule", "{e}");
    assert!(e.message.contains(needle), "expected {needle:?} in: {e}");
}

pub fn pages(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.matches("/Type/Page").count() - text.matches("/Type/Pages").count()
}

/// A plain colored PNG standing in for a logo or banner.
pub fn sample_png(path: &std::path::Path, w: u32, h: u32, color: [u8; 3]) {
    let mut e = png::Encoder::new(fs::File::create(path).unwrap(), w, h);
    e.set_color(png::ColorType::Rgb);
    let mut out = e.write_header().unwrap();
    out.write_image_data(&color.repeat((w * h) as usize))
        .unwrap();
}

/// Set ORGFIN_PDF_DIR to keep the rendered files for a look.
pub fn keep(name: &str, pdf: &[u8]) {
    assert!(pdf.starts_with(b"%PDF"));
    if let Ok(dir) = std::env::var("ORGFIN_PDF_DIR") {
        fs::write(std::path::Path::new(&dir).join(name), pdf).unwrap();
    }
}

/// A receipt with one item on it.
pub fn save_receipt(conn: &mut Connection, r: &ReceiptInput) -> Result<i64, AppError> {
    let input = PaperInput {
        id: r.id,
        expense_id: r.expense_id,
        date: r.date.clone(),
        reference: r.reference.clone(),
        own_money: false,
        items: vec![ItemInput {
            id: r.id,
            line_id: None,
            particulars: r.particulars.clone(),
            quantity_milli: r.quantity_milli,
            unit_cost: r.unit_cost,
            amount: r.amount,
        }],
    };
    liquidation::save_receipt(conn, &input)
}
