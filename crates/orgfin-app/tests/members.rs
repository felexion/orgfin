// SPDX-License-Identifier: GPL-3.0-or-later
//! Courses, and what members can ask for under RA 10173: a copy of their data
//! and its removal. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use std::fs;

use common::*;
use orgfin_app::courses::{self, CourseInput, TrackInput};
use orgfin_app::documents::{document_pdf, InCharge};
use orgfin_app::enrollment::{
    self, CollectInput, FeeItem, FeePart, Member, MemberInput, SessionInput,
};
use orgfin_app::fines::{self, EventInput, MarkInput};
use orgfin_app::membership::{self, FileKind};
use orgfin_app::notes::{self, NoteInput, NotePayment};
use orgfin_app::store::check_health;
use orgfin_app::{clearance, privacy, settings};

const DAY: &str = "2026-08-12";

fn input(id: &str, last: &str, first: &str) -> MemberInput {
    MemberInput {
        id: None,
        student_id: id.into(),
        last_name: last.into(),
        first_name: first.into(),
        middle_name: Some("Middle".into()),
        suffix: None,
        year_level: "2".into(),
        course_id: None,
        track_id: None,
        old_track: None,
    }
}

fn find(a: &mut App, id: i64) -> Member {
    let all = enrollment::list_members(a.db()).unwrap();
    all.into_iter().find(|m| m.id == id).unwrap()
}

fn track(id: Option<i64>, name: &str) -> TrackInput {
    TrackInput {
        id,
        name: name.into(),
        retired: false,
    }
}

fn course(id: Option<i64>, name: &str, tracks: Vec<TrackInput>) -> CourseInput {
    CourseInput {
        id,
        name: name.into(),
        full_name: None,
        retired: false,
        tracks,
    }
}

/// The list as it is, ready to change and save again.
fn listed(a: &mut App) -> Vec<CourseInput> {
    courses::list(a.db())
        .unwrap()
        .into_iter()
        .map(|c| CourseInput {
            id: Some(c.id),
            name: c.name,
            full_name: c.full_name,
            retired: c.retired,
            tracks: c
                .tracks
                .into_iter()
                .map(|t| TrackInput {
                    id: Some(t.id),
                    name: t.name,
                    retired: t.retired,
                })
                .collect(),
        })
        .collect()
}

/// Fees of 650.00 and a running session.
fn session(a: &mut App) -> i64 {
    let parts = vec![FeePart {
        fund_id: a.fund("MF"),
        amount: 650_00,
    }];
    let fee = FeeItem {
        id: None,
        name: "Department fee".into(),
        optional: false,
        parts,
    };
    enrollment::save_fee_schedule(a.db(), &[fee]).unwrap();
    let day = SessionInput {
        day: 1,
        date: DAY.into(),
        first_receipt_no: "0101".into(),
        opening_cash: 0,
        collectors: vec!["Alex Sample".into()],
    };
    enrollment::start_session(a.db(), &day).unwrap()
}

fn collect(a: &mut App, session_id: i64, member_id: i64, amount: i64, receipt: &str) {
    let input = CollectInput {
        session_id,
        member_id,
        optional_items: vec![],
        amount,
        receipt_no: receipt.into(),
        date: DAY.into(),
        received_by: Some("Alex Sample".into()),
    };
    enrollment::collect(a.db(), &input).unwrap();
}

/// Closes the semester and opens the next one, as closing will do.
fn next_semester(a: &mut App) {
    a.db()
        .execute_batch(
            "UPDATE semester SET status = 'closed', closed_at = '2026-12-18T00:00:00Z';
             INSERT INTO semester (academic_year_id, term, starts_on, ends_on, status)
             SELECT academic_year_id, '2', '2027-01-10', '2027-05-20', 'open' FROM semester;",
        )
        .unwrap();
}

fn cash(a: &mut App) -> Vec<i64> {
    a.db()
        .prepare("SELECT balance FROM fund_balance ORDER BY fund_id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn courses_follow_members_into_their_enrollment() {
    let mut a = app();
    let s = session(&mut a);
    // Typed before there was a list.
    let old = |text: &str, id: &str, last: &str| MemberInput {
        old_track: Some(text.into()),
        ..input(id, last, "Ana")
    };
    let ana = enrollment::save_member(a.db(), &old("networks", "26-0001", "Reyes")).unwrap();
    let ben = enrollment::save_member(a.db(), &old("Robots", "26-0002", "Abad")).unwrap();
    let cai = enrollment::save_member(a.db(), &input("26-0003", "Lim", "Cai")).unwrap();
    collect(&mut a, s, ana, 650_00, "0101");
    collect(&mut a, s, ben, 300_00, "0102");
    assert!(enrollment::get_session(a.db(), s)
        .unwrap()
        .courses
        .is_empty());

    let two = [
        course(
            None,
            "BS IT",
            vec![track(None, "Networks"), track(None, "Software")],
        ),
        course(None, "BS Physics", vec![]),
    ];
    refused(
        courses::save(a.db(), &[two[0].clone(), course(None, "bsit", vec![])]),
        "twice",
    );
    courses::save(a.db(), &two).unwrap();
    let list = courses::list(a.db()).unwrap();
    let (it, physics) = (list[0].id, list[1].id);
    let networks = list[0].tracks[0].id;

    // Only one course has Networks, so Ana's is known. Ben's is left to check.
    let m = find(&mut a, ana);
    assert_eq!(
        (m.course.as_deref(), m.track.as_deref(), m.old_track),
        (Some("BS IT"), Some("Networks"), None)
    );
    let left = courses::old_texts(a.db()).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(
        (left[0].text.as_str(), left[0].course_id, left[0].members),
        ("Robots", None, 1)
    );

    // With two courses, one has to be chosen, and a track has to be its own.
    let edit = |id: i64, sid: &str, last: &str, c, t| MemberInput {
        id: Some(id),
        course_id: c,
        track_id: t,
        ..input(sid, last, "Ana")
    };
    refused(
        enrollment::save_member(a.db(), &edit(cai, "26-0003", "Lim", None, None)),
        "Choose the course",
    );
    refused(
        enrollment::save_member(
            a.db(),
            &edit(cai, "26-0003", "Lim", Some(physics), Some(networks)),
        ),
        "track of BS Physics",
    );
    assert_eq!(courses::set_course(a.db(), &[ben, cai], it).unwrap(), 2);
    let left = courses::old_texts(a.db()).unwrap();
    assert_eq!((left.len(), left[0].course_id), (1, Some(it)));
    let software = list[0].tracks[1].id;
    courses::settle_text(a.db(), "Robots", Some(it), Some(it), Some(software)).unwrap();
    assert!(courses::old_texts(a.db()).unwrap().is_empty());
    assert_eq!(find(&mut a, ben).track.as_deref(), Some("Software"));

    // The enrollment has it too, and so do the counts and the list.
    let counts = enrollment::get_session(a.db(), s).unwrap().courses;
    assert_eq!(counts.len(), 1);
    assert_eq!(
        (
            counts[0].course.as_deref(),
            counts[0].full,
            counts[0].partial
        ),
        (Some("BS IT"), 1, 1)
    );
    let list = membership::member_list(a.db(), None).unwrap();
    assert_eq!(list.courses, [("BS IT".to_owned(), 1, 1)]);
    assert_eq!(list.rows[0].track, "Software");

    // A shifter's closed semesters keep the old course.
    next_semester(&mut a);
    let shift = edit(ana, "26-0001", "Reyes", Some(physics), None);
    enrollment::save_member(a.db(), &shift).unwrap();
    let was: i64 = a
        .db()
        .query_row(
            "SELECT course_id FROM enrollment WHERE member_id = ?1",
            [ana],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(was, it);

    // Used ones retire instead of going away, and two names can trade places.
    let mut change = listed(&mut a);
    let gone = change.remove(0);
    refused(courses::save(a.db(), &change), "Retire it instead");
    change.insert(
        0,
        CourseInput {
            retired: true,
            ..gone
        },
    );
    let names = (change[0].name.clone(), change[1].name.clone());
    (change[0].name, change[1].name) = (names.1, names.0);
    courses::save(a.db(), &change).unwrap();
    assert_eq!(courses::list(a.db()).unwrap()[0].name, "BS Physics");
    refused(courses::set_course(a.db(), &[cai], it), "from the list");
    // The one course left fills itself in.
    let dee = enrollment::save_member(a.db(), &input("26-0004", "Dee", "Dee")).unwrap();
    assert_eq!(find(&mut a, dee).course_id, Some(physics));
}

/// Ana paid, was fined and waived, and signed a note that she paid.
fn history(a: &mut App) -> i64 {
    let s = session(a);
    let list = [course(None, "BS IT", vec![track(None, "Networks")])];
    courses::save(a.db(), &list).unwrap();
    let ana = enrollment::save_member(a.db(), &input("26-0001", "Reyes", "Ana")).unwrap();
    a.db()
        .execute("UPDATE member SET created_at = '2026-08-12T00:00:00Z'", [])
        .unwrap();
    collect(a, s, ana, 260_00, "0101");
    notes::set_expected_members(a.db(), 100).unwrap();
    let note = NoteInput {
        member_id: ana,
        fines: vec![],
        issued_on: DAY.into(),
        due_on: None,
        reason: "hardship".into(),
        explanation: "A private family matter.".into(),
        documents_verified: true,
        approved_by: "Cris Example".into(),
    };
    let App { store, conn, .. } = &mut *a;
    let conn = conn.as_mut().unwrap();
    clearance::issue(conn, store, ana, "2026-09-01", &InCharge::default()).unwrap();
    notes::issue(conn, store, &note).unwrap();
    let event = EventInput {
        id: None,
        name: "Opening Salvo".into(),
        date: "2026-09-02".into(),
        rate: 50_00,
    };
    let e = fines::save_event(a.db(), &event).unwrap();
    let mark = MarkInput {
        member_id: ana,
        missed_in: Some(true),
        missed_out: Some(false),
    };
    fines::save_attendance(a.db(), e, &[mark]).unwrap();
    ana
}

fn settle(a: &mut App, member: i64) {
    let (note, owed): (i64, i64) = a
        .db()
        .query_row(
            "SELECT id, amount FROM promissory_note WHERE member_id = ?1",
            [member],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let pay = NotePayment {
        note_id: note,
        amount: owed,
        receipt_no: "0200".into(),
        date: "2026-09-05".into(),
        received_by: None,
        session_id: None,
    };
    notes::pay(a.db(), &pay).unwrap();
    let fine: i64 = a
        .db()
        .query_row("SELECT id FROM fine WHERE member_id = ?1", [member], |r| {
            r.get(0)
        })
        .unwrap();
    fines::waive(a.db(), &[fine], "2026-09-06", "Ana was in the hospital").unwrap();
}

/// What the organization says about privacy, in Settings.
fn promise(a: &mut App, years: Option<i64>) {
    let o = &a.s.organization;
    let (name, contact) = (o.name.clone(), "Alex Sample, sample@example.org");
    let saved = settings::settings(a.db()).unwrap();
    assert_eq!(saved.organization.name, name);
    a.db()
        .execute(
            "UPDATE org SET privacy_contact = ?1, retention_years = ?2",
            (contact, years),
        )
        .unwrap();
}

#[test]
fn a_member_gets_a_copy_of_their_data() {
    let mut a = app();
    let ana = history(&mut a);
    let store = a.store.clone();
    for (format, name) in [
        (FileKind::Pdf, "member-data.pdf"),
        (FileKind::Xlsx, "member-data.xlsx"),
    ] {
        let mut file = Vec::new();
        privacy::export(a.db(), &store, ana, format, "2026-09-10", |b| {
            file = b.to_vec();
            Ok(())
        })
        .unwrap();
        if format == FileKind::Pdf {
            keep(name, &file);
        } else if let Ok(dir) = std::env::var("ORGFIN_PDF_DIR") {
            fs::write(std::path::Path::new(&dir).join(name), &file).unwrap();
        }
        assert!(!file.is_empty());
    }
    let logged: i64 = a
        .db()
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'export_member_data' AND entity_id = ?1",
            [ana],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(logged, 2);
}

#[test]
fn details_are_removed_only_when_nothing_needs_them() {
    let mut a = app();
    let ana = history(&mut a);
    let store = a.store.clone();
    let late = "2032-01-01";
    let blocked = |a: &mut App, day: &str| privacy::check(a.db(), ana, day).unwrap().blocked;
    assert!(blocked(&mut a, late).unwrap().contains("still owe"));
    settle(&mut a, ana);
    assert!(blocked(&mut a, late).unwrap().contains("enrolled"));
    next_semester(&mut a);
    assert!(blocked(&mut a, late).unwrap().contains("Set how long"));
    promise(&mut a, Some(5));
    // The semester ended on December 18, 2026.
    let st = privacy::check(a.db(), ana, "2031-12-18").unwrap();
    assert_eq!(st.keep_until.as_deref(), Some("2031-12-18"));
    assert!(st.blocked.unwrap().contains("kept until"));
    refused(
        privacy::remove(a.db(), &store, ana, "Alex Sample", "2031-12-18"),
        "can't be removed yet",
    );
    assert_eq!(
        privacy::overview(a.db(), "2031-12-19").unwrap().due.len(),
        1
    );

    let papers = |a: &mut App| -> Vec<(i64, String, bool)> {
        a.db()
            .prepare(
                "SELECT id, data_json, pdf_attachment_id IS NOT NULL FROM document ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let before = papers(&mut a);
    assert_eq!(before.len(), 2);
    for p in &before {
        document_pdf(a.db(), &store, p.0).unwrap();
    }
    let before_cash = cash(&mut a);
    privacy::remove(a.db(), &store, ana, "Alex Sample", "2031-12-19").unwrap();

    // Amounts and receipts are as they were, and no name is left in the file.
    assert_eq!(cash(&mut a), before_cash);
    let receipts: Vec<(String, String)> = a
        .db()
        .prepare("SELECT receipt_no, payer_name FROM collection_receipt ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let label = format!("Former member, no. {ana}");
    assert_eq!(
        receipts,
        [
            ("0101".to_owned(), label.clone()),
            ("0200".to_owned(), label.clone())
        ]
    );
    for (_, data, has_pdf) in papers(&mut a) {
        assert!(data.contains(&label) && !has_pdf, "{data}");
    }
    let file = fs::read(store.dir.join("orgfin.sqlite")).unwrap();
    // The reason typed for the waiver stays in the change history.
    for word in ["Reyes", "REYES", "26-0001", "family matter"] {
        assert!(
            !file.windows(word.len()).any(|w| w == word.as_bytes()),
            "{word} is still in the books"
        );
    }
    check_health(a.db()).unwrap();
    assert!(enrollment::list_members(a.db()).unwrap().is_empty());
    let o = privacy::overview(a.db(), "2031-12-19").unwrap();
    assert!(o.due.is_empty());
    assert_eq!(
        (o.removed[0].member_id, o.removed[0].by.as_str()),
        (ana, "Alex Sample")
    );
    // The papers still print, without the name.
    let (_, _, pdf) = document_pdf(a.db(), &store, before[0].0).unwrap();
    keep("removed.pdf", &pdf);
    refused(
        privacy::remove(a.db(), &store, ana, "Alex Sample", late),
        "does not exist",
    );
    let again = MemberInput {
        id: Some(ana),
        ..input("26-0001", "Reyes", "Ana")
    };
    refused(
        enrollment::save_member(a.db(), &again),
        "This member's details were removed",
    );
}

#[test]
fn the_privacy_notice_prints_what_was_promised() {
    let mut a = app();
    let store = a.store.clone();
    refused(
        privacy::issue_notice(a.db(), &store, DAY),
        "who members can ask",
    );
    promise(&mut a, Some(5));
    let doc = privacy::issue_notice(a.db(), &store, DAY).unwrap();
    assert_eq!(doc.number, "ORGFIN-SCS-MPN-AY2627-001");
    let (_, _, pdf) = document_pdf(a.db(), &store, doc.document_id).unwrap();
    keep("notice.pdf", &pdf);
    assert_eq!(pages(&pdf), 1);
}
