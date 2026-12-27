// SPDX-License-Identifier: GPL-3.0-or-later
//! Enrollment days from the fee schedule to the list for the Secretary
//! General, and the files attached to records. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use std::fs;

use common::*;
use orgfin_app::enrollment::{self, *};
use orgfin_app::files::{self, Target};
use orgfin_app::membership::{self, FileKind};
use orgfin_app::resolutions::{self, ResolutionInput};
use orgfin_app::settings::{self, Appearance};
use orgfin_app::{backup, Store};

const TODAY: &str = "2026-08-24";

fn fees(a: &App) -> Vec<FeeItem> {
    let item = |name: &str, optional, parts: &[(&str, i64)]| FeeItem {
        id: None,
        name: name.into(),
        optional,
        parts: parts
            .iter()
            .map(|(f, amount)| FeePart {
                fund_id: a.fund(f),
                amount: *amount,
            })
            .collect(),
    };
    vec![
        item(
            "Membership fee",
            false,
            &[("MF", 50_00), ("SA", 430_00), ("PP", 170_00)],
        ),
        item("Shirt", true, &[("SHIRT", 350_00)]),
    ]
}

fn member(a: &mut App, id: &str, last: &str, first: &str, year: &str) -> i64 {
    enrollment::save_member(
        a.db(),
        &MemberInput {
            id: None,
            student_id: id.into(),
            last_name: last.into(),
            first_name: first.into(),
            middle_name: None,
            suffix: None,
            year_level: year.into(),
            course_id: None,
            track_id: None,
            old_track: None,
        },
    )
    .unwrap()
}

fn session(day: i64, first: &str) -> SessionInput {
    SessionInput {
        day,
        date: TODAY.into(),
        first_receipt_no: first.into(),
        opening_cash: 500_00,
        collectors: vec!["Alex Sample".into(), " ".into()],
    }
}

fn pay(session_id: i64, member_id: i64, amount: i64, receipt: &str) -> CollectInput {
    CollectInput {
        session_id,
        member_id,
        optional_items: vec![],
        amount,
        receipt_no: receipt.into(),
        date: TODAY.into(),
        received_by: Some("Alex Sample".into()),
    }
}

/// Books with fees and a running Day 1 session.
fn day_one() -> (App, i64) {
    let mut a = app();
    let f = fees(&a);
    enrollment::save_fee_schedule(a.db(), &f).unwrap();
    let s = enrollment::start_session(a.db(), &session(1, "0101")).unwrap();
    (a, s)
}

#[test]
fn an_enrollment_day() {
    let mut a = app();
    refused(
        enrollment::start_session(a.db(), &session(1, "0101")),
        "fees first",
    );
    let f = fees(&a);
    enrollment::save_fee_schedule(a.db(), &f).unwrap();
    let day1 = enrollment::start_session(a.db(), &session(1, "0101")).unwrap();
    refused(
        enrollment::start_session(a.db(), &session(2, "0201")),
        "has not ended",
    );
    let shirt = enrollment::fee_schedule(a.db()).unwrap().items[1]
        .id
        .unwrap();
    let ana = member(&mut a, "26-0001", "Reyes", "Ana", "1");
    let ben = member(&mut a, "26-0002", "Abad", "Ben", "1");

    // Full payment with a shirt, then a part payment.
    let mut p = pay(day1, ana, 1_000_00, "0101");
    p.optional_items = vec![shirt];
    assert_eq!(enrollment::collect(a.db(), &p).unwrap().balance, 0);
    refused(
        enrollment::collect(a.db(), &pay(day1, ana, 1_00, "0102")),
        "already paid in full",
    );
    refused(
        enrollment::collect(a.db(), &pay(day1, ben, 259_99, "0102")),
        "at least",
    );
    refused(
        enrollment::collect(a.db(), &pay(day1, ben, 650_01, "0102")),
        "too much",
    );
    assert_eq!(
        enrollment::collect(a.db(), &pay(day1, ben, 260_00, "0103"))
            .unwrap()
            .balance,
        390_00
    );
    assert_eq!(a.cash_in("cash_on_hand"), 1_260_00);
    assert_eq!(a.balance("SHIRT").0, 350_00);
    assert!(enrollment::fee_schedule(a.db()).unwrap().locked);
    refused(enrollment::save_fee_schedule(a.db(), &f), "can't change");

    let d = enrollment::get_session(a.db(), day1).unwrap();
    assert_eq!(d.gaps, ["0102"]);
    assert_eq!(d.next_receipt_no.as_deref(), Some("0104"));
    assert_eq!(d.session.members, 2);
    assert_eq!(d.session.collectors, ["Alex Sample"]);
    // The skipped page turns out to be spoiled.
    enrollment::void_receipt(a.db(), Some(day1), "0102", TODAY).unwrap();
    refused(
        enrollment::void_receipt(a.db(), Some(day1), "0103", TODAY),
        "already recorded",
    );
    let d = enrollment::get_session(a.db(), day1).unwrap();
    assert!(d.gaps.is_empty());
    assert_eq!(d.next_receipt_no.as_deref(), Some("0104"));

    // Lunch break.
    enrollment::pause_session(a.db(), day1).unwrap();
    refused(
        enrollment::collect(a.db(), &pay(day1, ben, 390_00, "0104")),
        "paused",
    );
    refused(enrollment::pause_session(a.db(), day1), "not running");
    enrollment::resume_session(a.db(), day1).unwrap();
    refused(enrollment::resume_session(a.db(), day1), "already running");

    // The box is 10 pesos short. It is recorded and nothing is posted.
    let end = enrollment::end_session(a.db(), day1, 1_750_00, &[]).unwrap();
    assert_eq!(
        (end.state, end.expected_cash, end.counted_cash),
        ("ended", 1_760_00, Some(1_750_00))
    );
    assert_eq!(a.cash_in("cash_on_hand"), 1_260_00);
    refused(
        enrollment::resume_session(a.db(), day1),
        "can't be reopened",
    );
    refused(
        enrollment::end_session(a.db(), day1, 0, &[]),
        "already ended",
    );
    refused(
        enrollment::collect(a.db(), &pay(day1, ben, 390_00, "0104")),
        "ended",
    );

    // Day 2: Ben pays the rest and stays a Day 1 member.
    let day2 = enrollment::start_session(a.db(), &session(2, "0201")).unwrap();
    enrollment::collect(a.db(), &pay(day2, ben, 390_00, "0201")).unwrap();
    let list = membership::member_list(a.db(), Some(day1)).unwrap();
    assert_eq!(list.rows[0].name, "Abad, Ben");
    assert_eq!(list.rows[0].receipts, "0103, 0201");
    assert_eq!(list.rows[0].status, "Confirmed, paid in full");
    assert!(membership::member_list(a.db(), Some(day2))
        .unwrap()
        .rows
        .is_empty());
    assert_eq!(enrollment::list_sessions(a.db()).unwrap().len(), 2);
}

#[test]
fn a_wrong_receipt_is_corrected_after_the_day_ended() {
    let (mut a, s) = day_one();
    let ana = member(&mut a, "26-0001", "Reyes", "Ana", "1");
    let e = enrollment::collect(a.db(), &pay(s, ana, 650_00, "0110"))
        .unwrap()
        .entry_id;
    enrollment::end_session(a.db(), s, 800_00, &[]).unwrap();
    let mut fix = CorrectionInput {
        entry_id: e,
        amount: 100_00,
        receipt_no: "0101".into(),
        date: "2026-08-25".into(),
        reason: "Typed the full fee".into(),
        recorded_by: "Alex Sample".into(),
    };
    refused(enrollment::correct(a.db(), &fix), "at least");
    fix.amount = 300_00;
    let e2 = enrollment::correct(a.db(), &fix).unwrap();
    assert_eq!(a.cash_in("cash_on_hand"), 300_00);
    refused(enrollment::correct(a.db(), &fix), "already undone");
    let d = enrollment::get_session(a.db(), s).unwrap();
    assert_eq!(d.session.collected, 300_00);
    // What was expected at the count stays on record.
    assert_eq!(d.session.expected_cash, 1_150_00);
    let list = membership::member_list(a.db(), None).unwrap();
    assert_eq!(list.rows[0].receipts, "0101");
    assert_eq!(list.rows[0].status, "Confirmed, partly paid");
    assert_eq!(list.summary, [("1st year", 0, 1)]);

    // Undone altogether, she is no member; paying again on Day 2 enrolls her
    // there.
    enrollment::undo(a.db(), e2, "2026-08-25", "Wrong student", "Alex Sample").unwrap();
    assert!(membership::member_list(a.db(), None)
        .unwrap()
        .rows
        .is_empty());
    let day2 = enrollment::start_session(a.db(), &session(2, "0201")).unwrap();
    enrollment::collect(a.db(), &pay(day2, ana, 650_00, "0201")).unwrap();
    let list = membership::member_list(a.db(), Some(day2)).unwrap();
    assert_eq!(list.rows[0].receipts, "0201");
    assert!(membership::member_list(a.db(), Some(s))
        .unwrap()
        .rows
        .is_empty());
}

#[test]
fn a_receipt_number_used_twice_is_flagged() {
    let (mut a, s) = day_one();
    let ana = member(&mut a, "26-0001", "Reyes", "Ana", "1");
    let ben = member(&mut a, "26-0002", "Abad", "Ben", "1");
    enrollment::collect(a.db(), &pay(s, ana, 650_00, "0101")).unwrap();
    enrollment::collect(a.db(), &pay(s, ben, 650_00, "0101")).unwrap();
    let d = enrollment::get_session(a.db(), s).unwrap();
    assert!(d.receipts.iter().all(|r| r.duplicate));
}

#[test]
fn members_are_one_per_student_id() {
    let mut a = app();
    let ana = member(&mut a, "26-0001", "Reyes", "Ana", "1");
    let mut again = MemberInput {
        id: None,
        student_id: " 26-0001 ".into(),
        last_name: "Abad".into(),
        first_name: "Ben".into(),
        middle_name: None,
        suffix: None,
        year_level: "2".into(),
        course_id: None,
        track_id: None,
        old_track: None,
    };
    refused(enrollment::save_member(a.db(), &again), "already belongs");
    again.id = Some(ana);
    enrollment::save_member(a.db(), &again).unwrap();
    assert_eq!(
        enrollment::list_members(a.db()).unwrap()[0].name,
        "Abad, Ben"
    );
    again.year_level = "9".into();
    assert!(enrollment::save_member(a.db(), &again).is_err());
}

#[test]
fn the_membership_list_exports() {
    let (mut a, s) = day_one();
    let store = Store::new(a.store.dir.clone());
    refused(
        membership::export(a.db(), &store, Some(s), FileKind::Pdf, TODAY, |_| Ok(())),
        "No member",
    );
    for i in 0..70 {
        let year = ["1", "2", "3", "4", "irregular"][i % 5];
        let m = member(
            &mut a,
            &format!("26-{i:04}"),
            &format!("Peña{i:02}"),
            "=1+1",
            year,
        );
        let amount = if i % 7 == 0 { 300_00 } else { 650_00 };
        enrollment::collect(a.db(), &pay(s, m, amount, &format!("{:04}", 101 + i))).unwrap();
    }
    let mut pdf = Vec::new();
    // A file that can't be saved takes no number.
    assert!(
        membership::export(a.db(), &store, None, FileKind::Pdf, TODAY, |_| Err(
            orgfin_app::common::rule("The disk is full.")
        ))
        .is_err()
    );
    let first = membership::export(a.db(), &store, None, FileKind::Pdf, TODAY, |b| {
        pdf = b.to_vec();
        Ok(())
    })
    .unwrap();
    assert_eq!(first, "ORGFIN-SCS-ML-AY2627-001");
    keep("members.pdf", &pdf);
    assert!(pages(&pdf) > 1);
    let mut xlsx = Vec::new();
    membership::export(a.db(), &store, Some(s), FileKind::Xlsx, TODAY, |b| {
        xlsx = b.to_vec();
        Ok(())
    })
    .unwrap();
    assert!(xlsx.starts_with(b"PK"));
    if let Ok(dir) = std::env::var("ORGFIN_PDF_DIR") {
        fs::write(std::path::Path::new(&dir).join("members.xlsx"), &xlsx).unwrap();
    }
    let list = membership::member_list(a.db(), None).unwrap();
    assert_eq!(list.summary.len(), 5);
    assert_eq!(list.summary.iter().map(|y| y.1 + y.2).sum::<usize>(), 70);
    let logged: i64 = a
        .db()
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'export_members'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(logged, 2);
}

#[test]
fn files_stay_with_their_record_and_its_backup() {
    let mut a = app();
    let store = Store::new(a.store.dir.clone());
    let res = resolutions::save_resolution(
        a.db(),
        &ResolutionInput {
            id: None,
            number: "21".into(),
            title: "Sample".into(),
            adopted_on: TODAY.into(),
            sponsor_name: None,
            sponsor_position: None,
            notes: None,
            authorized_funds: vec![],
        },
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let scan = dir.path().join("Resolution 21.exe.pdf");
    fs::write(&scan, b"%PDF-1.7 sample").unwrap();
    let target = Target::Resolution(res);
    let id = files::add(a.db(), &store, target, &scan).unwrap();
    refused(
        files::add(a.db(), &store, target, &scan),
        "already attached",
    );
    refused(
        files::add(a.db(), &store, Target::Expense(99), &scan),
        "does not exist",
    );
    let fake = dir.path().join("notes.pdf");
    fs::write(&fake, b"MZ not a pdf").unwrap();
    refused(files::add(a.db(), &store, target, &fake), "Choose a PDF");

    let out = dir.path().join("b.orgfin-backup");
    backup::create(a.db(), &store, PASS, "manual", &out).unwrap();
    files::remove(a.db(), id).unwrap();
    assert!(files::list(a.db(), target).unwrap().is_empty());
    refused(files::remove(a.db(), id), "already removed");

    backup::restore(&mut a.conn, &store, &out, PASS, None).unwrap();
    assert_eq!(
        files::list(a.db(), target).unwrap()[0].name,
        "Resolution 21.exe.pdf"
    );
    let (stem, ext, bytes) = files::read(a.db(), &store, id).unwrap();
    assert_eq!((stem.ends_with("Resolution 21.exe"), ext), (true, "pdf"));
    assert_eq!(bytes, b"%PDF-1.7 sample");
}

/// Books made with the v0.1 alpha open, after a backup of the old file.
#[test]
fn alpha_books_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let mut old = rusqlite::Connection::open(dir.path().join("orgfin.sqlite")).unwrap();
    orgfin_db::configure(&old).unwrap();
    orgfin_db::migrations().to_version(&mut old, 2).unwrap();
    settings::setup(&mut old, &setup_input()).unwrap();
    drop(old);
    let mut conn = backup::open_with_migration_backup(&store, None).unwrap();
    assert!(store.backups().join("before-migration-v2.sqlite").exists());
    let s = settings::settings(&conn).unwrap();
    assert_eq!(s.appearance.accent, "#262626");
    enrollment::save_fee_schedule(
        &mut conn,
        &[FeeItem {
            id: None,
            name: "Membership fee".into(),
            optional: false,
            parts: vec![FeePart {
                fund_id: s.funds.iter().find(|f| f.code == "MF").unwrap().id,
                amount: 650_00,
            }],
        }],
    )
    .unwrap();
    enrollment::start_session(&mut conn, &session(1, "0101")).unwrap();
    let saved = backup::create_automatic(&conn, &store, PASS, "session-end").unwrap();
    assert!(saved.path.to_string_lossy().contains("session-end"));
}

/// An update of the books that fails halfway leaves them as they were.
#[test]
fn a_failed_upgrade_is_undone() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let mut old = rusqlite::Connection::open(dir.path().join("orgfin.sqlite")).unwrap();
    orgfin_db::configure(&old).unwrap();
    orgfin_db::migrations().to_version(&mut old, 2).unwrap();
    settings::setup(&mut old, &setup_input()).unwrap();
    // The last migration makes this table, so only it fails.
    old.execute_batch("CREATE TABLE meeting (x)").unwrap();
    drop(old);
    for _ in 0..2 {
        refused(
            backup::open_with_migration_backup(&store, None),
            "put back as they were",
        );
        assert_eq!(store.schema_on_disk().unwrap(), Some(2));
    }
    let old = rusqlite::Connection::open(dir.path().join("orgfin.sqlite")).unwrap();
    let orgs: i64 = old
        .query_row("SELECT COUNT(*) FROM org", [], |r| r.get(0))
        .unwrap();
    assert_eq!(orgs, 1);
    old.execute_batch("DROP TABLE meeting").unwrap();
    drop(old);
    backup::open_with_migration_backup(&store, None).unwrap();
}

#[test]
fn appearance_and_logo() {
    let mut a = app();
    let store = Store::new(a.store.dir.clone());
    assert_eq!(a.s.appearance.theme, "system");
    let look = |accent: &str, theme: &str| Appearance {
        accent: accent.into(),
        theme: theme.into(),
    };
    refused(
        settings::set_appearance(a.db(), &look("green", "dark")),
        "#262626",
    );
    refused(
        settings::set_appearance(a.db(), &look("#1D6FA5", "blue")),
        "theme",
    );
    settings::set_appearance(a.db(), &look("#1D6FA5", "dark")).unwrap();
    assert_eq!(
        settings::settings(a.db()).unwrap().appearance.accent,
        "#1d6fa5"
    );
    assert!(settings::logo(a.db(), &store).unwrap().is_none());
    let png = a.store.dir.join("logo.png");
    sample_png(&png, 8, 8, [1, 2, 3]);
    settings::set_image(a.db(), &store, "logo", Some(&png)).unwrap();
    let (mime, bytes) = settings::logo(a.db(), &store).unwrap().unwrap();
    assert_eq!(mime, "image/png");
    assert_eq!(bytes, fs::read(&png).unwrap());
}

/// The first 0.2.0-alpha builds were green without anyone choosing it.
#[test]
fn early_green_books_turn_neutral() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    orgfin_db::configure(&conn).unwrap();
    orgfin_db::migrations().to_version(&mut conn, 3).unwrap();
    settings::setup(&mut conn, &setup_input()).unwrap();
    conn.execute("UPDATE org SET accent = '#1f8a5b'", [])
        .unwrap();
    orgfin_db::migrations().to_latest(&mut conn).unwrap();
    assert_eq!(settings::appearance(&conn).unwrap().accent, "#262626");
}
