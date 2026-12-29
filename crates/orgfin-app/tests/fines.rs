// SPDX-License-Identifier: GPL-3.0-or-later
//! Events, fines, and the import of a fines sheet. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use std::path::PathBuf;

use common::*;
use orgfin_app::enrollment::{self, MemberInput};
use orgfin_app::fines::{self, *};
use orgfin_app::fines_import::{self, *};
use orgfin_app::store::check_health;
use rust_xlsxwriter::{Format, Workbook};

fn member(a: &mut App, id: &str, last: &str, first: &str) -> i64 {
    enrollment::save_member(
        a.db(),
        &MemberInput {
            id: None,
            student_id: id.into(),
            last_name: last.into(),
            first_name: first.into(),
            middle_name: None,
            suffix: None,
            year_level: "1".into(),
            course_id: None,
            track_id: None,
            old_track: None,
        },
    )
    .unwrap()
}

fn event(name: &str, date: &str) -> EventInput {
    EventInput {
        id: None,
        name: name.into(),
        date: date.into(),
        rate: 50_00,
    }
}

fn mark(member_id: i64, missed_in: Option<bool>, missed_out: Option<bool>) -> MarkInput {
    MarkInput {
        member_id,
        missed_in,
        missed_out,
    }
}

fn pay(fines: Vec<i64>, amount: i64, receipt: &str) -> FinesPayment {
    FinesPayment {
        fines,
        amount,
        receipt_no: receipt.into(),
        date: "2026-09-25".into(),
        received_by: Some("Alex Sample".into()),
        session_id: None,
    }
}

fn row(a: &mut App, member: i64) -> FinesRow {
    let s = fines::sheet(a.db()).unwrap();
    s.rows.into_iter().find(|r| r.member_id == member).unwrap()
}

const YES: Option<bool> = Some(true);
const NO: Option<bool> = Some(false);

#[test]
fn fines_are_recorded_collected_and_waived() {
    let mut a = app();
    let ana = member(&mut a, "26-0001", "Reyes", "Ana");
    let ben = member(&mut a, "26-0002", "Abad", "Ben");
    let salvo = fines::save_event(a.db(), &event("Opening Salvo", "2026-09-01")).unwrap();
    let ga = fines::save_event(a.db(), &event("1st General Assembly", "2026-09-20")).unwrap();
    refused(
        fines::save_event(a.db(), &event("opening salvo", "2026-09-02")),
        "already an event",
    );

    let n =
        fines::save_attendance(a.db(), salvo, &[mark(ana, YES, NO), mark(ben, NO, NO)]).unwrap();
    assert_eq!(n, 2);
    // Ben's sign-out is not recorded, so only his sign-in can cost him.
    fines::save_attendance(a.db(), ga, &[mark(ana, YES, YES), mark(ben, YES, None)]).unwrap();
    // The same again changes nothing.
    let same = fines::save_attendance(a.db(), ga, &[mark(ben, YES, None)]).unwrap();
    assert_eq!(same, 0);

    let r = row(&mut a, ana);
    assert_eq!((r.charged, r.paid), (150_00, 0));
    assert_eq!(row(&mut a, ben).charged, 50_00);

    // The fine for an event is fixed once attendance is in.
    let mut dearer = event("Opening Salvo", "2026-09-01");
    dearer.id = Some(salvo);
    dearer.rate = 100_00;
    refused(fines::save_event(a.db(), &dearer), "stays");

    // One receipt for both of Ana's fines.
    let ids: Vec<i64> = r.marks.iter().map(|m| m.fine_id).collect();
    let bens = row(&mut a, ben).marks[1].fine_id;
    let attended = row(&mut a, ben).marks[0].fine_id;
    refused(
        fines::collect(a.db(), &pay(ids.clone(), 100_00, "0501")),
        "come to",
    );
    refused(
        fines::collect(a.db(), &pay(vec![ids[0], bens], 100_00, "0501")),
        "one member",
    );
    refused(
        fines::collect(a.db(), &pay(vec![ids[0], ids[0]], 100_00, "0501")),
        "once",
    );
    refused(
        fines::collect(a.db(), &pay(vec![attended], 0, "0501")),
        "Nothing is owed",
    );
    let mut early = pay(ids.clone(), 150_00, "0501");
    early.date = "2026-09-10".into();
    refused(fines::collect(a.db(), &early), "can't be before");
    let entry = fines::collect(a.db(), &pay(ids.clone(), 150_00, "0501")).unwrap();
    assert_eq!(a.balance("FINES").0, 150_00);
    assert_eq!(a.cash_in("cash_on_hand"), 150_00);
    assert_eq!(row(&mut a, ana).paid, 150_00);
    let s = fines::sheet(a.db()).unwrap();
    assert_eq!(s.receipts.len(), 1);
    assert_eq!(s.next_receipt_no.as_deref(), Some("0502"));

    // A paid fine can't be paid again, waived, or changed on the sheet.
    refused(
        fines::collect(a.db(), &pay(vec![ids[0]], 50_00, "0502")),
        "paid",
    );
    refused(
        fines::waive(a.db(), &[ids[0]], "2026-09-26", "Excused"),
        "Nothing is owed",
    );
    refused(
        fines::save_attendance(a.db(), salvo, &[mark(ben, YES, NO), mark(ana, NO, NO)]),
        "already paid",
    );
    // All or nothing: Ben's change went back too.
    assert_eq!(row(&mut a, ben).charged, 50_00);
    refused(fines::delete_event(a.db(), salvo), "already collected");
    let mut later = event("Opening Salvo", "2026-09-30");
    later.id = Some(salvo);
    refused(fines::save_event(a.db(), &later), "can't be before");

    // Undone, the fines are owed again and the money is out.
    fines::undo(a.db(), entry, "2026-09-26", "Wrong student", "Alex Sample").unwrap();
    refused(
        fines::undo(a.db(), entry, "2026-09-26", "Again", "Alex Sample"),
        "already undone",
    );
    assert_eq!(a.balance("FINES").0, 0);
    let r = row(&mut a, ana);
    assert_eq!((r.charged, r.paid), (150_00, 0));
    refused(
        fines::save_attendance(a.db(), salvo, &[mark(ana, None, None)]),
        "undone",
    );
    fines::save_attendance(a.db(), salvo, &[mark(ana, NO, NO)]).unwrap();
    assert_eq!(row(&mut a, ana).charged, 100_00);

    // Waived, nothing is owed, and it can be taken back.
    refused(fines::waive(a.db(), &[ids[1]], "2026-09-26", " "), "reason");
    fines::waive(a.db(), &[ids[1]], "2026-09-26", "Sick, with a certificate").unwrap();
    let r = row(&mut a, ana);
    assert_eq!(r.charged, 0);
    assert_eq!(
        r.marks[1].waived_reason.as_deref(),
        Some("Sick, with a certificate")
    );
    refused(
        fines::collect(a.db(), &pay(vec![ids[1]], 100_00, "0502")),
        "waived",
    );
    refused(
        fines::save_attendance(a.db(), ga, &[mark(ana, NO, NO)]),
        "waived",
    );
    fines::unwaive(a.db(), &[ids[1]]).unwrap();
    refused(fines::unwaive(a.db(), &[ids[1]]), "not waived");
    assert_eq!(row(&mut a, ana).charged, 100_00);

    // An event nobody paid for can go, with its attendance.
    let extra = fines::save_event(a.db(), &event("Typed twice", "2026-09-21")).unwrap();
    fines::save_attendance(a.db(), extra, &[mark(ben, YES, YES)]).unwrap();
    fines::delete_event(a.db(), extra).unwrap();
    assert_eq!(row(&mut a, ben).charged, 50_00);
    check_health(a.db()).unwrap();
}

/// A sheet like the paper one: merged event names over IN and OUT, a gap,
/// and a TOTAL. `None` is a blank cell.
fn write_sheet(a: &App, name: &str, rows: &[(&str, &str, [Option<f64>; 4], f64)]) -> PathBuf {
    let mut book = Workbook::new();
    let center = Format::new();
    book.add_worksheet().set_name("Notes").unwrap();
    let s = book.add_worksheet();
    s.set_name("Fines").unwrap();
    s.write(2, 0, "ID No.").unwrap();
    s.write(2, 1, "Student").unwrap();
    s.merge_range(1, 2, 1, 3, "Opening Salvo", &center).unwrap();
    s.merge_range(1, 4, 1, 5, "1st General Assembly", &center)
        .unwrap();
    for c in [2, 4] {
        s.write(2, c, "IN").unwrap();
        s.write(2, c + 1, "OUT").unwrap();
    }
    s.write(1, 7, "TOTAL").unwrap();
    for (r, (id, student, cells, total)) in (3u32..).zip(rows) {
        // An ID that Excel took for a number.
        match id.parse::<f64>() {
            Ok(n) => s.write(r, 0, n).unwrap(),
            Err(_) => s.write(r, 0, *id).unwrap(),
        };
        s.write(r, 1, *student).unwrap();
        for (c, v) in (2u16..).zip(cells) {
            if let Some(v) = v {
                s.write(r, c, *v).unwrap();
            }
        }
        s.write(r, 7, *total).unwrap();
    }
    let path = a.store.dir.join(name);
    book.save(&path).unwrap();
    path
}

fn choices(p: &Preview) -> ImportInput {
    ImportInput {
        hash: p.hash.clone(),
        layout: p.layout.clone(),
        events: p
            .events
            .iter()
            .map(|e| EventChoice {
                column: e.column,
                name: e.name.clone(),
                date: "2026-09-01".into(),
            })
            .collect(),
        rows: p
            .rows
            .iter()
            .filter_map(|r| Some((r.row, r.member_id?)))
            .collect(),
    }
}

#[test]
fn a_fines_sheet_is_imported() {
    let mut a = app();
    let ana = member(&mut a, "2026-0001", "Reyes", "Ana");
    let ben = member(&mut a, "20260002", "Abad", "Ben");
    let cai = member(&mut a, "2026-0003", "Peña", "Cai");
    let some = |v: [f64; 4]| v.map(Some);
    let path = write_sheet(
        &a,
        "fines.xlsx",
        &[
            (
                "2026-0001",
                "Ana Reyes",
                some([0.0, 0.0, 50.0, 50.0]),
                100.0,
            ),
            (
                "20260002",
                "Abad, Ben",
                [Some(50.0), Some(0.0), None, None],
                50.0,
            ),
            // Known by name only, and its total is wrong.
            ("", "PENA, CAI Q.", some([50.0, 50.0, 0.0, 0.0]), 50.0),
            (
                "2026-0009",
                "Dee, Nobody",
                some([50.0, 0.0, 0.0, 0.0]),
                50.0,
            ),
            ("2026-0001", "Reyes, Ana", some([0.0, 0.0, 0.0, 0.0]), 0.0),
        ],
    );
    let p = fines_import::preview(a.db(), &path, &Layout::default()).unwrap();
    // Nothing is written by looking.
    assert!(fines::sheet(a.db()).unwrap().events.is_empty());
    assert_eq!(p.sheets, ["Notes", "Fines"]);
    assert_eq!(p.layout.sheet.as_deref(), Some("Fines"));
    assert_eq!(
        (p.layout.id_column, p.layout.name_column),
        (Some(0), Some(1))
    );
    assert_eq!(p.columns[0].label, "A: ID No.");
    let names: Vec<_> = p.events.iter().map(|e| (e.name.as_str(), e.rate)).collect();
    assert_eq!(
        names,
        [("Opening Salvo", 50_00), ("1st General Assembly", 50_00)]
    );
    let found: Vec<_> = p.rows.iter().map(|r| (r.member_id, r.matched_by)).collect();
    assert_eq!(
        found,
        [
            (Some(ana), Some("id")),
            (Some(ben), Some("id")),
            (Some(cai), Some("name")),
            (None, None),
            (None, None),
        ]
    );
    assert_eq!(p.rows[0].row, 4);
    assert!(p.rows[0].problems.is_empty());
    assert!(p.rows[2].problems[0].contains("add up to"));
    assert!(p.rows[4].problems[0].contains("Same student as row 4"));

    let done = fines_import::import(a.db(), &path, &choices(&p)).unwrap();
    assert_eq!((done.new_events, done.written), (2, 5));
    assert!(done.kept.is_empty());
    let r = row(&mut a, ben);
    assert_eq!(r.charged, 50_00);
    // A blank stays blank: no record for the assembly.
    assert_eq!(r.marks.len(), 1);
    assert_eq!(row(&mut a, cai).charged, 100_00);

    // Ana pays, then a corrected file comes in. Her paid fine stays, blanks
    // erase nothing, and Cai's change is announced first.
    let ga = row(&mut a, ana).marks[1].fine_id;
    fines::collect(a.db(), &pay(vec![ga], 100_00, "0501")).unwrap();
    let path = write_sheet(
        &a,
        "fines.xlsx",
        &[
            ("2026-0001", "Ana Reyes", some([0.0, 0.0, 0.0, 50.0]), 50.0),
            ("20260002", "Abad, Ben", [None; 4], 0.0),
            (
                "2026-0003",
                "Peña, Cai",
                some([0.0, 50.0, 0.0, 75.0]),
                125.0,
            ),
        ],
    );
    refused(
        fines_import::import(a.db(), &path, &choices(&p)),
        "changed since",
    );
    let p = fines_import::preview(a.db(), &path, &Layout::default()).unwrap();
    assert_eq!(p.events[0].existing_date.as_deref(), Some("2026-09-01"));
    assert!(p.rows[2].changes[0].contains("Opening Salvo IN"));
    assert!(p.rows[2].problems[0].contains("not this event's fine"));
    let done = fines_import::import(a.db(), &path, &choices(&p)).unwrap();
    assert_eq!((done.new_events, done.written), (0, 1));
    assert_eq!(
        done.kept,
        ["Reyes, Ana: 1st General Assembly, already paid"]
    );
    assert_eq!(row(&mut a, ben).charged, 50_00);
    // The 75 was not a fine of this event, so the 0 before it stays.
    assert_eq!(row(&mut a, cai).charged, 50_00);
    check_health(a.db()).unwrap();
}

#[test]
fn a_file_that_is_not_a_fines_sheet_is_refused() {
    let mut a = app();
    let path = a.store.dir.join("other.xlsx");
    std::fs::write(&path, b"not a workbook").unwrap();
    refused(
        fines_import::preview(a.db(), &path, &Layout::default()),
        "can't be read",
    );
    let mut book = Workbook::new();
    book.add_worksheet().write(0, 0, "Name").unwrap();
    book.save(&path).unwrap();
    refused(
        fines_import::preview(a.db(), &path, &Layout::default()),
        "IN and OUT",
    );
}
