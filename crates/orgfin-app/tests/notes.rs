// SPDX-License-Identifier: GPL-3.0-or-later
//! Promissory notes, the clearance check, old notes from Excel, and the
//! Summary of Collection. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use std::path::PathBuf;

use common::*;
use orgfin_app::clearance::{self, Scope, Standing};
use orgfin_app::documents::{document_pdf, InCharge};
use orgfin_app::enrollment::{
    self, CollectInput, CorrectionInput, FeeItem, FeePart, MemberInput, SessionInput,
};
use orgfin_app::fines::{self, EventInput, FinesPayment, MarkInput};
use orgfin_app::membership::FileKind;
use orgfin_app::notes::{self, Note, NoteInput, NotePayment};
use orgfin_app::notes_import::{self, NotesImport, NotesLayout};
use orgfin_app::store::check_health;
use orgfin_app::{cash, soc};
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
            old_track: Some("Sample Track".into()),
        },
    )
    .unwrap()
}

/// A fee of 650.00 into two funds, and a running session.
fn session(a: &mut App) -> i64 {
    let parts = vec![
        FeePart {
            fund_id: a.fund("SA"),
            amount: 205_00,
        },
        FeePart {
            fund_id: a.fund("PP"),
            amount: 445_00,
        },
    ];
    enrollment::save_fee_schedule(
        a.db(),
        &[FeeItem {
            id: None,
            name: "Department fee".into(),
            optional: false,
            parts,
        }],
    )
    .unwrap();
    enrollment::start_session(
        a.db(),
        &SessionInput {
            day: 1,
            date: "2026-08-12".into(),
            first_receipt_no: "0101".into(),
            opening_cash: 100_00,
            collectors: vec!["Alex Sample".into(), "Bea Sample".into()],
        },
    )
    .unwrap()
}

fn collect(session: i64, member: i64, amount: i64, receipt: &str) -> CollectInput {
    CollectInput {
        session_id: session,
        member_id: member,
        optional_items: vec![],
        amount,
        receipt_no: receipt.into(),
        date: "2026-08-12".into(),
        received_by: None,
    }
}

fn note(member: i64, fines: Vec<i64>, issued: &str) -> NoteInput {
    NoteInput {
        member_id: member,
        fines,
        issued_on: issued.into(),
        due_on: None,
        reason: "hardship".into(),
        explanation: "The allowance comes at the end of the month.".into(),
        documents_verified: true,
        approved_by: "Cris Example".into(),
    }
}

fn payment(id: i64, amount: i64, receipt: &str, date: &str) -> NotePayment {
    NotePayment {
        note_id: id,
        amount,
        receipt_no: receipt.into(),
        date: date.into(),
        received_by: None,
        session_id: None,
    }
}

fn open_note(a: &mut App, member: i64) -> Note {
    let all = notes::book(a.db()).unwrap().notes;
    all.into_iter()
        .find(|n| n.member_id == member && n.status == "open")
        .expect("an open note")
}

fn standing(a: &mut App, member: i64) -> Standing {
    let all = clearance::list(a.db()).unwrap();
    all.into_iter().find(|s| s.member_id == member).unwrap()
}

/// One missed sign-in and sign-out at an event: 100.00.
fn fine(a: &mut App, member: i64, event: &str) -> i64 {
    let e = fines::save_event(
        a.db(),
        &EventInput {
            id: None,
            name: event.into(),
            date: "2026-09-01".into(),
            rate: 50_00,
        },
    )
    .unwrap();
    let mark = MarkInput {
        member_id: member,
        missed_in: Some(true),
        missed_out: Some(true),
    };
    fines::save_attendance(a.db(), e, &[mark]).unwrap();
    let sheet = fines::sheet(a.db()).unwrap();
    let row = sheet.rows.iter().find(|r| r.member_id == member).unwrap();
    row.marks.iter().find(|m| m.event_id == e).unwrap().fine_id
}

fn pdf(a: &mut App, document: i64, name: &str) -> usize {
    let App { store, conn, .. } = a;
    let (_, _, bytes) = document_pdf(conn.as_ref().unwrap(), store, document).unwrap();
    keep(name, &bytes);
    pages(&bytes)
}

fn issue(
    a: &mut App,
    input: &NoteInput,
) -> Result<orgfin_app::documents::Issued, orgfin_app::AppError> {
    let App { store, conn, .. } = a;
    notes::issue(conn.as_mut().unwrap(), store, input)
}

#[test]
fn a_fee_note_is_issued_paid_and_undone() {
    let mut a = app();
    let s = session(&mut a);
    let ana = member(&mut a, "26-0001", "Reyes", "Ana");
    let ben = member(&mut a, "26-0002", "Abad", "Ben");
    refused(
        issue(&mut a, &note(ana, vec![], "2026-08-12")),
        "has not paid anything",
    );
    let first = enrollment::collect(a.db(), &collect(s, ana, 260_00, "0101")).unwrap();
    enrollment::collect(a.db(), &collect(s, ben, 300_00, "0102")).unwrap();
    refused(
        issue(&mut a, &note(ana, vec![], "2026-08-12")),
        "how many members you expect",
    );
    refused(notes::set_expected_members(a.db(), 0), "at least 1");
    notes::set_expected_members(a.db(), 19).unwrap();
    refused(
        issue(&mut a, &note(ana, vec![], "2026-08-11")),
        "can't be before",
    );
    let mut unexplained = note(ana, vec![], "2026-08-12");
    unexplained.explanation = " ".into();
    refused(issue(&mut a, &unexplained), "explanation is required");

    let doc = issue(&mut a, &note(ana, vec![], "2026-08-12")).unwrap();
    assert_eq!(doc.number, "ORGFIN-SCS-PN-AY2627-001");
    assert_eq!(pdf(&mut a, doc.document_id, "note.pdf"), 1);
    let n = open_note(&mut a, ana);
    assert_eq!((n.amount, n.due_on.as_str()), (390_00, "2026-09-12"));
    assert_eq!(n.number.as_deref(), Some("ORGFIN-SCS-PN-AY2627-001"));
    // 10% of 19 is one note.
    refused(
        issue(&mut a, &note(ben, vec![], "2026-08-12")),
        "All 1 promissory notes",
    );
    refused(
        issue(&mut a, &note(ana, vec![], "2026-08-12")),
        "still has an unpaid",
    );

    // The balance is paid through the note, and what it was worked out from
    // stays put.
    refused(
        enrollment::collect(a.db(), &collect(s, ana, 390_00, "0103")),
        "signed a promissory note",
    );
    refused(
        enrollment::undo(a.db(), first.entry_id, "2026-08-12", "wrong", "Alex"),
        "Void it",
    );
    refused(
        cash::reverse(a.db(), first.entry_id, "2026-08-12", "wrong", "Alex"),
        "Void it",
    );
    let fix = |amount, receipt: &str| CorrectionInput {
        entry_id: first.entry_id,
        amount,
        receipt_no: receipt.into(),
        date: "2026-08-12".into(),
        reason: "typed wrong".into(),
        recorded_by: "Alex".into(),
    };
    refused(enrollment::correct(a.db(), &fix(300_00, "0101")), "Void it");
    enrollment::correct(a.db(), &fix(260_00, "0111")).unwrap();

    let route = notes::route(a.db(), n.id, "2026-09-12").unwrap();
    assert_eq!(
        route.iter().map(|r| r.amount).collect::<Vec<_>>(),
        [123_00, 267_00]
    );
    let late = notes::route(a.db(), n.id, "2026-09-13").unwrap();
    assert_eq!((late.len(), late[0].amount), (1, 390_00));
    assert_eq!(late[0].fund, "Overdue Promissory Payment Fund");
    refused(
        notes::pay(a.db(), &payment(n.id, 100_00, "0200", "2026-09-10")),
        "paid in full, once",
    );
    let before = a.balance("SA").0;
    let entry = notes::pay(a.db(), &payment(n.id, 390_00, "0200", "2026-09-12")).unwrap();
    assert_eq!(a.balance("SA").0 - before, 123_00);
    let book = notes::book(a.db()).unwrap();
    assert_eq!(book.notes[0].status, "paid");
    assert_eq!(book.notes[0].receipt_no.as_deref(), Some("0200"));
    assert_eq!(book.next_receipt_no.as_deref(), Some("0201"));
    refused(
        notes::void(a.db(), n.id, "2026-09-13", "mistake"),
        "already paid",
    );
    refused(
        enrollment::undo(a.db(), first.entry_id, "2026-09-13", "wrong", "Alex"),
        "already undone",
    );

    // Undone, then paid late: all of it to the overdue fund.
    notes::undo(a.db(), entry, "2026-09-13", "wrong note", "Alex").unwrap();
    refused(
        notes::undo(a.db(), entry, "2026-09-13", "again", "Alex"),
        "already undone",
    );
    notes::pay(a.db(), &payment(n.id, 390_00, "0201", "2026-09-13")).unwrap();
    assert_eq!(a.balance("OVERDUE_PN").0, 390_00);
    assert_eq!(a.balance("SA").0, before);
    let m = enrollment::list_members(a.db()).unwrap();
    let ana_now = m.iter().find(|m| m.id == ana).unwrap();
    assert_eq!((ana_now.paid, ana_now.note_id), (Some(650_00), None));
    check_health(a.db()).unwrap();
}

#[test]
fn a_fines_note_covers_its_fines_until_voided() {
    let mut a = app();
    let ana = member(&mut a, "26-0001", "Reyes", "Ana");
    let ben = member(&mut a, "26-0002", "Abad", "Ben");
    let one = fine(&mut a, ana, "Opening Salvo");
    let two = fine(&mut a, ana, "1st General Assembly");
    let bens = fine(&mut a, ben, "Cleanup Day");
    refused(
        issue(&mut a, &note(ana, vec![one, bens], "2026-09-05")),
        "one member",
    );
    refused(
        issue(&mut a, &note(ana, vec![bens], "2026-09-05")),
        "not the fines of",
    );
    let doc = issue(&mut a, &note(ana, vec![one, two], "2026-09-05")).unwrap();
    assert_eq!(doc.number, "ORGFIN-SCS-PNF-AY2627-001");
    assert_eq!(pdf(&mut a, doc.document_id, "note-fines.pdf"), 1);
    let n = open_note(&mut a, ana);
    assert_eq!((n.amount, n.events.len()), (200_00, 2));

    let pay_fine = |fine| FinesPayment {
        fines: vec![fine],
        amount: 100_00,
        receipt_no: "0300".into(),
        date: "2026-09-10".into(),
        received_by: None,
        session_id: None,
    };
    refused(
        fines::collect(a.db(), &pay_fine(one)),
        "on a promissory note",
    );
    refused(
        fines::waive(a.db(), &[one], "2026-09-10", "excused"),
        "on a promissory note",
    );
    refused(
        issue(&mut a, &note(ana, vec![two], "2026-09-06")),
        "still has an unpaid",
    );

    notes::pay(a.db(), &payment(n.id, 200_00, "0301", "2026-09-10")).unwrap();
    assert_eq!(a.balance("FINES").0, 200_00);
    // Paid through the note, so it can't be collected a second time.
    refused(
        fines::collect(a.db(), &pay_fine(one)),
        "on a promissory note",
    );
    let sheet = fines::sheet(a.db()).unwrap();
    let row = sheet.rows.iter().find(|r| r.member_id == ana).unwrap();
    assert_eq!((row.charged, row.paid), (200_00, 200_00));
    assert_eq!(row.marks[0].note.as_deref(), Some("paid"));

    // A voided note frees its fine for another note.
    issue(&mut a, &note(ben, vec![bens], "2026-09-05")).unwrap();
    let n = open_note(&mut a, ben);
    notes::void(a.db(), n.id, "2026-09-06", "wrong date").unwrap();
    refused(
        notes::pay(a.db(), &payment(n.id, 100_00, "0302", "2026-09-07")),
        "void",
    );
    let again = issue(&mut a, &note(ben, vec![bens], "2026-10-31")).unwrap();
    assert_eq!(again.number, "ORGFIN-SCS-PNF-AY2627-003");
    // A month after the 31st is the last day of a shorter month.
    assert_eq!(open_note(&mut a, ben).due_on, "2026-11-30");
    check_health(a.db()).unwrap();
}

#[test]
fn a_member_is_cleared_only_when_nothing_is_owed() {
    let mut a = app();
    let s = session(&mut a);
    let ana = member(&mut a, "26-0001", "Reyes", "Ana");
    enrollment::collect(a.db(), &collect(s, ana, 260_00, "0101")).unwrap();
    let f = fine(&mut a, ana, "Opening Salvo");
    let st = standing(&mut a, ana);
    assert_eq!((st.enrolled, st.owed, st.debts.len()), (true, 490_00, 2));
    assert_eq!(
        st.debts[0].what,
        "Membership fees, 1st Semester, AY 2026-2027"
    );

    notes::set_expected_members(a.db(), 100).unwrap();
    issue(&mut a, &note(ana, vec![], "2026-08-12")).unwrap();
    // The balance is now the note, counted once.
    let st = standing(&mut a, ana);
    assert_eq!((st.owed, st.debts[0].kind), (490_00, "note"));

    let nobody = InCharge::default();
    let App { store, conn, .. } = &mut a;
    let conn = conn.as_mut().unwrap();
    let doc = clearance::issue(conn, store, ana, "2026-09-20", &nobody).unwrap();
    assert_eq!(doc.number, "ORGFIN-SCS-SA-AY2627-001");
    for (scope, format, name) in [
        (Scope::All, FileKind::Pdf, "balances.pdf"),
        (Scope::Notes, FileKind::Pdf, "balances-notes.pdf"),
        (Scope::All, FileKind::Xlsx, "balances.xlsx"),
    ] {
        let mut file = Vec::new();
        clearance::export(conn, store, scope, format, "2026-09-20", |b| {
            file = b.to_vec();
            Ok(())
        })
        .unwrap();
        if format == FileKind::Pdf {
            keep(name, &file);
        }
        assert!(!file.is_empty());
    }
    pdf(&mut a, doc.document_id, "statement.pdf");

    let n = open_note(&mut a, ana);
    notes::pay(a.db(), &payment(n.id, 390_00, "0200", "2026-09-12")).unwrap();
    fines::collect(
        a.db(),
        &FinesPayment {
            fines: vec![f],
            amount: 100_00,
            receipt_no: "0201".into(),
            date: "2026-09-12".into(),
            received_by: None,
            session_id: None,
        },
    )
    .unwrap();
    let App { store, conn, .. } = &mut a;
    let conn = conn.as_mut().unwrap();
    let doc = clearance::issue(conn, store, ana, "2026-09-21", &nobody).unwrap();
    assert_eq!(doc.number, "ORGFIN-SCS-FC-AY2627-001");
    refused(
        clearance::export(conn, store, Scope::All, FileKind::Pdf, "2026-09-21", |_| {
            Ok(())
        }),
        "Nobody owes",
    );
    assert_eq!(pdf(&mut a, doc.document_id, "clearance.pdf"), 1);
    let st = standing(&mut a, ana);
    assert_eq!(st.owed, 0);
    assert_eq!(st.clearance.unwrap().number, doc.number);
}

#[test]
fn the_summary_of_collection_adds_up() {
    let mut a = app();
    let s = session(&mut a);
    let ana = member(&mut a, "26-0001", "Reyes", "Ana");
    let ben = member(&mut a, "26-0002", "Abad", "Ben");
    let f = fine(&mut a, ben, "Opening Salvo");
    enrollment::collect(a.db(), &collect(s, ana, 260_00, "0101")).unwrap();
    let bens = enrollment::collect(a.db(), &collect(s, ben, 650_00, "0102")).unwrap();
    // A fine paid at the same table goes into the same box.
    fines::collect(
        a.db(),
        &FinesPayment {
            fines: vec![f],
            amount: 100_00,
            receipt_no: "0103".into(),
            date: "2026-09-02".into(),
            received_by: None,
            session_id: Some(s),
        },
    )
    .unwrap();
    let nobody = InCharge::default();
    {
        let App { store, conn, .. } = &mut a;
        let conn = conn.as_mut().unwrap();
        refused(
            soc::issue(conn, store, s, "2026-09-02", &nobody),
            "End the session first",
        );
    }
    let pieces = [(500_00, 2), (100_00, 1), (5_00, 1), (1_00, 0)];
    refused(
        enrollment::end_session(a.db(), s, 1_110_00, &pieces),
        "don't add up",
    );
    let end = enrollment::end_session(a.db(), s, 1_105_00, &pieces).unwrap();
    assert_eq!((end.expected_cash, end.members), (1_110_00, 2));
    let detail = enrollment::get_session(a.db(), s).unwrap();
    assert_eq!(detail.receipts[0].pays.as_deref(), Some("fines"));

    let App { store, conn, .. } = &mut a;
    let db = conn.as_mut().unwrap();
    let doc = soc::issue(db, store, s, "2026-09-02", &nobody).unwrap();
    assert_eq!(doc.number, "ORGFIN-SCS-SOC-AY2627-001");
    let printed = |db: &rusqlite::Connection, id: i64| -> serde_json::Value {
        let text: String = db
            .query_row("SELECT data_json FROM document WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap();
        serde_json::from_str(&text).unwrap()
    };
    let d = printed(db, doc.document_id);
    assert_eq!(d["receiptRange"], "0101 to 0103");
    assert_eq!(
        (&d["result"], &d["difference"]),
        (&"short".into(), &"PHP 5.00".into())
    );
    assert_eq!(d["schedules"][0]["total"], "PHP 910.00");
    assert_eq!(d["schedules"][0]["lines"][0]["label"], "Full payment");
    assert_eq!(d["schedules"][1]["total"], "PHP 100.00");
    assert_eq!(
        (&d["students"], d["pieces"].as_array().unwrap().len()),
        (&2.into(), 3)
    );

    // The receipt was for 645: correcting it explains the shortage.
    enrollment::correct(
        db,
        &CorrectionInput {
            entry_id: bens.entry_id,
            amount: 645_00,
            receipt_no: "0102".into(),
            date: "2026-09-03".into(),
            reason: "typed wrong".into(),
            recorded_by: "Alex".into(),
        },
    )
    .unwrap();
    let new = soc::issue(db, store, s, "2026-09-03", &nobody).unwrap();
    let d = printed(db, new.document_id);
    assert_eq!(d["result"], "exact");
    let old: String = db
        .query_row(
            "SELECT status FROM document WHERE id = ?1",
            [doc.document_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old, "void");
    let session = enrollment::get_session(db, s).unwrap().session;
    assert_eq!(session.soc_number, Some(new.number));
    // One more, dated before the last: that one is not void before its date.
    soc::issue(db, store, s, "2026-09-02", &nobody).unwrap();
    let voided: String = db
        .query_row(
            "SELECT voided_on FROM document WHERE id = ?1",
            [new.document_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(voided, "2026-09-03");
    assert_eq!(pdf(&mut a, new.document_id, "soc.pdf"), 1);
    check_health(a.db()).unwrap();
}

fn old_sheet(path: &std::path::Path) {
    let mut book = Workbook::new();
    let day = Format::new().set_num_format("mm/dd/yyyy");
    let sheet = book.add_worksheet();
    sheet
        .write_string(0, 0, "Promissory notes, sample")
        .unwrap();
    for (c, t) in [
        "No.",
        "Promissory Reference",
        "Date",
        "Date Paid",
        "Unpaid Balance",
        "Name of Enrolee",
        "Year and Course",
        "Enrollment Fee",
        "Department Shirt",
        "Fines",
        "Promised Date",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string(2, c as u16, *t).unwrap();
    }
    type Row<'a> = (&'a str, f64, &'a str, &'a str, [f64; 3], &'a str);
    let rows: [Row; 6] = [
        ("PN-1", 390.0, "Ana Reyes", "1 BSIT", [390.0, 0.0, 0.0], ""),
        (
            "PN-2",
            500.0,
            "Lim, Carla",
            "4 BSIT",
            [650.0, 350.0, 0.0],
            "",
        ),
        ("PN-3", 200.0, "Lim, Carla", "4 BSIT", [0.0, 0.0, 200.0], ""),
        (
            "PN-4",
            100.0,
            "Dizon, Dan",
            "3 BSIT",
            [100.0, 0.0, 0.0],
            "10/01/2025",
        ),
        ("PN-5", 100.0, "Uy, Eve", "3 BSIT", [100.0, 0.0, 0.0], ""),
        ("", 1290.0, "Total", "", [0.0, 0.0, 0.0], ""),
    ];
    for (i, (reference, owed, name, year, parts, paid)) in rows.iter().enumerate() {
        let r = i as u32 + 3;
        sheet.write_string(r, 1, *reference).unwrap();
        if *reference == "PN-5" {
            sheet.write_string(r, 2, "someday").unwrap();
        } else {
            let d = rust_xlsxwriter::ExcelDateTime::from_ymd(2025, 9, 1).unwrap();
            sheet.write_datetime_with_format(r, 2, &d, &day).unwrap();
            sheet.write_string(r, 10, "October 1, 2025").unwrap();
        }
        sheet.write_string(r, 3, *paid).unwrap();
        sheet.write_number(r, 4, *owed).unwrap();
        sheet.write_string(r, 5, *name).unwrap();
        sheet.write_string(r, 6, *year).unwrap();
        for (k, p) in parts.iter().enumerate() {
            sheet.write_number(r, 7 + k as u16, *p).unwrap();
        }
    }
    book.save(path).unwrap();
}

#[test]
fn old_notes_come_in_from_excel() {
    let mut a = app();
    let ana = member(&mut a, "26-0001", "Reyes", "Ana");
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("old.xlsx");
    old_sheet(&path);
    let p = notes_import::preview(a.db(), &path, &NotesLayout::default()).unwrap();
    let states: Vec<_> = p.rows.iter().map(|r| r.state).collect();
    assert_eq!(states, ["ready", "ready", "ready", "paid", "unreadable"]);
    assert_eq!(
        (p.rows[0].member_id, p.rows[0].matched_by),
        (Some(ana), Some("name"))
    );
    assert_eq!(p.rows[0].issued_on.as_deref(), Some("2025-09-01"));
    assert_eq!(p.rows[0].due_on.as_deref(), Some("2025-10-01"));
    // 500 left of 1,000 is half of each part.
    let r = &p.rows[1];
    assert_eq!(
        (r.fee, r.shirt, r.fines, r.member_id),
        (325_00, 175_00, 0, None)
    );

    let input = |rows| NotesImport {
        hash: p.hash.clone(),
        layout: p.layout.clone(),
        rows,
    };
    refused(
        notes_import::import(a.db(), &path, &input(vec![(p.rows[3].row, None)])),
        "can't be imported",
    );
    let all = vec![
        (p.rows[0].row, Some(ana)),
        (p.rows[1].row, None),
        (p.rows[2].row, None),
    ];
    let done = notes_import::import(a.db(), &path, &input(all)).unwrap();
    assert_eq!((done.notes, done.new_members, done.total), (3, 1, 1_090_00));
    let people = enrollment::list_members(a.db()).unwrap();
    let carla = people.iter().find(|m| m.last_name == "Lim").unwrap();
    assert_eq!(
        (carla.year_level.as_deref(), carla.old_track.as_deref()),
        (Some("4"), Some("BSIT"))
    );

    let again = notes_import::preview(a.db(), &path, &NotesLayout::default()).unwrap();
    assert!(again.rows[..3].iter().all(|r| r.state == "known"));

    // Late by now, so it goes to the overdue fund. Ana can't sign a new one.
    let n = open_note(&mut a, ana);
    assert_eq!(n.reference.as_deref(), Some("PN-1"));
    let s = session(&mut a);
    notes::set_expected_members(a.db(), 100).unwrap();
    enrollment::collect(a.db(), &collect(s, ana, 260_00, "0101")).unwrap();
    refused(
        issue(&mut a, &note(ana, vec![], "2026-08-12")),
        "still has an unpaid",
    );
    notes::pay(a.db(), &payment(n.id, 390_00, "0102", "2026-08-12")).unwrap();
    assert_eq!(a.balance("OVERDUE_PN").0, 390_00);
    issue(&mut a, &note(ana, vec![], "2026-08-12")).unwrap();
    check_health(a.db()).unwrap();
}
