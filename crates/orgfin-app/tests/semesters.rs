// SPDX-License-Identifier: GPL-3.0-or-later
//! Closing a semester and looking at it afterwards. All people are invented.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use common::*;
use orgfin_app::booklets::{self, BookletInput};
use orgfin_app::calendar::{self, Meeting};
use orgfin_app::cash::{self, IncomeInput, OpeningInput, OpeningLine, TransferInput};
use orgfin_app::documents::{self, InCharge};
use orgfin_app::enrollment::{self, *};
use orgfin_app::fines::{self, EventInput, FinesPayment, MarkInput};
use orgfin_app::membership::{self, FileKind};
use orgfin_app::notes::{self, NoteInput, NotePayment};
use orgfin_app::semesters::{self, *};
use orgfin_app::settings::{self, AcademicYear, FundInput, Officer, SemesterInput};
use orgfin_app::store::check_health;
use orgfin_app::{backup, clearance, common as app_common, overview, statements, turnover};

const DAY: &str = "2026-12-18";

fn member(a: &mut App, id: &str, last: &str) -> i64 {
    enrollment::save_member(
        a.db(),
        &MemberInput {
            id: None,
            student_id: id.into(),
            last_name: last.into(),
            first_name: "Ana".into(),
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

/// One semester with a paid member, one who owes fees, one with a note and
/// one with a fine. Returns those members and the fine.
fn semester(a: &mut App) -> ([i64; 4], i64) {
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
    let who = [
        member(a, "26-0001", "Abad"),
        member(a, "26-0002", "Baluyot"),
        member(a, "26-0003", "Cruz"),
        member(a, "26-0004", "Dizon"),
    ];
    let session = enrollment::start_session(
        a.db(),
        &SessionInput {
            day: 1,
            date: "2026-08-12".into(),
            first_receipt_no: "0001".into(),
            opening_cash: 0,
            collectors: vec!["Alex Sample".into()],
        },
    )
    .unwrap();
    for (i, (m, amount)) in who
        .into_iter()
        .zip([300_00, 150_00, 150_00, 300_00])
        .enumerate()
    {
        enrollment::collect(
            a.db(),
            &CollectInput {
                session_id: session,
                member_id: m,
                optional_items: vec![],
                amount,
                receipt_no: format!("000{}", i + 1),
                date: "2026-08-12".into(),
                received_by: None,
            },
        )
        .unwrap();
    }
    refused(
        semesters::close(
            a.conn.as_mut().unwrap(),
            &a.store,
            &input(a_counts(900_00)),
            |_| Ok(()),
        ),
        "End the enrollment session first",
    );
    enrollment::end_session(a.db(), session, 900_00, &[]).unwrap();
    notes::set_expected_members(a.db(), 100).unwrap();
    let store = a.store.clone();
    notes::issue(
        a.db(),
        &store,
        &NoteInput {
            member_id: who[2],
            fines: vec![],
            issued_on: "2026-08-12".into(),
            due_on: Some("2027-02-01".into()),
            reason: "hardship".into(),
            explanation: "Waiting for a scholarship".into(),
            documents_verified: true,
            approved_by: "Cris Example".into(),
        },
    )
    .unwrap();
    let event = fines::save_event(
        a.db(),
        &EventInput {
            id: None,
            name: "1st General Assembly".into(),
            date: "2026-09-20".into(),
            rate: 50_00,
        },
    )
    .unwrap();
    fines::save_attendance(
        a.db(),
        event,
        &[MarkInput {
            member_id: who[3],
            missed_in: Some(true),
            missed_out: Some(false),
        }],
    )
    .unwrap();
    let fine = fines::sheet(a.db()).unwrap().rows[3].marks[0].fine_id;
    (who, fine)
}

fn a_counts(cash: i64) -> Vec<i64> {
    vec![cash, 0]
}

/// Cash on Hand is the second location of the sample setup, Petty Cash the
/// third.
fn input(counts: Vec<i64>) -> CloseInput {
    CloseInput {
        date: DAY.into(),
        by: "Alex Sample".into(),
        counts: counts
            .into_iter()
            .zip(2..)
            .map(|(counted, location_id)| Count {
                location_id,
                counted,
                note: None,
            })
            .collect(),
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
            expected_members: Some(4),
            fees: vec![],
        },
    }
}

fn close(a: &mut App, i: &CloseInput) {
    let store = a.store.clone();
    semesters::close(a.conn.as_mut().unwrap(), &a.store, i, |c| {
        backup::create_automatic(c, &store, PASS, backup::BEFORE_CLOSING).map(drop)
    })
    .unwrap();
    a.s = settings::settings(a.conn.as_ref().unwrap()).unwrap();
}

#[test]
fn a_semester_closes_and_the_next_one_opens() {
    let mut a = app();
    let (who, fine) = semester(&mut a);
    let old_mf = a.fund("MF");

    let p = semesters::prepare(a.db(), DAY).unwrap();
    assert!(p.checks.iter().all(|c| c.level != "stop"), "{:?}", p.checks);
    assert!(p
        .checks
        .iter()
        .any(|c| c.level == "look" && c.title.contains("900.00")));
    assert_eq!(p.places.len(), 2);
    assert_eq!(p.places[0].expected, 900_00);
    assert_eq!(p.leftovers.iter().map(|l| l.amount).sum::<i64>(), 900_00);
    assert_eq!(p.last_entry.as_deref(), Some("2026-08-12"));
    assert_eq!(p.next.semester.term, "2");
    assert_eq!(p.next.expected_members, Some(4));
    assert_eq!(p.next.fees.len(), 1);

    // The count has to agree, or be explained.
    refused(
        semesters::close(
            a.conn.as_mut().unwrap(),
            &a.store,
            &input(a_counts(890_00)),
            |_| Ok(()),
        ),
        "Say why they differ",
    );
    refused(
        semesters::close(a.conn.as_mut().unwrap(), &a.store, &input(vec![]), |_| {
            Ok(())
        }),
        "Count the cash in Cash on Hand",
    );
    let mut early = input(a_counts(900_00));
    early.date = "2026-08-01".into();
    refused(
        semesters::close(a.conn.as_mut().unwrap(), &a.store, &early, |_| Ok(())),
        "can't be before the last entry",
    );
    let mut same = input(a_counts(900_00));
    same.next.semester.term = "1".into();
    refused(
        semesters::close(a.conn.as_mut().unwrap(), &a.store, &same, |_| Ok(())),
        "Choose a later term",
    );
    // Without a backup nothing changes.
    let failed = semesters::close(
        a.conn.as_mut().unwrap(),
        &a.store,
        &input(a_counts(900_00)),
        |_| Err(app_common::rule("The drive is full.")),
    );
    refused(failed, "The drive is full");
    assert_eq!(semesters::list(a.db()).unwrap().len(), 1);

    let mut i = input(a_counts(890_00));
    i.counts[0].note = Some("A 10 peso coin is missing".into());
    i.next.fees = p.next.fees;
    i.next.fees[0].parts[1].amount = 300_00;
    close(&mut a, &i);
    check_health(a.db()).unwrap();
    // Ten newer backups don't push out the one from before closing.
    for i in 0..12 {
        std::fs::write(a.store.backups().join(format!("{i}.orgfin")), "").unwrap();
    }
    let store = a.store.clone();
    backup::create_automatic(a.db(), &store, PASS, "session-end").unwrap();
    let kept: Vec<String> = std::fs::read_dir(store.backups())
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(kept.len(), 11);
    assert!(kept.iter().any(|f| f.contains("before-closing")));

    let list = semesters::list(a.db()).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].label, "2nd Semester, AY 2026-2027");
    assert!(list[0].closing.is_none());
    let c = list[1].closing.as_ref().unwrap();
    assert_eq!((c.carried, c.counts[0].counted), (900_00, 890_00));

    // The leftovers are in one fund, every fund is there again, and the money
    // is where it was.
    assert_ne!(a.fund("MF"), old_mf);
    assert_eq!(a.balance("PREV_SEM"), (900_00, 900_00));
    assert_eq!(a.balance("MF"), (0, 0));
    assert_eq!(a.cash_in("cash_on_hand"), 900_00);
    let fees = enrollment::fee_schedule(a.db()).unwrap();
    assert!(!fees.locked);
    assert_eq!(fees.items[0].parts[0].fund_id, a.fund("MF"));
    assert_eq!(fees.items[0].parts[1].amount, 300_00);
    assert_eq!(notes::policy(a.db()).unwrap().expected_members, Some(4));
    assert_eq!(
        a.s.officers
            .iter()
            .filter(|o| !o.full_name.is_empty())
            .count(),
        3
    );
    let o = overview::overview(a.db(), "2027-01-12").unwrap();
    assert!(!o.can_open_balances);
    let opening = OpeningInput {
        date: "2027-01-12".into(),
        lines: vec![OpeningLine {
            fund_id: a.fund("MF"),
            location_id: a.place("bank"),
            amount: 1_00,
        }],
    };
    refused(
        cash::opening_balances(a.db(), &opening),
        "only for the first semester",
    );

    // What members owed is still theirs.
    let owed: Vec<i64> = clearance::list(a.db())
        .unwrap()
        .iter()
        .map(|s| s.owed)
        .collect();
    assert_eq!(owed, [0, 150_00, 150_00, 50_00]);
    let sheet = fines::sheet(a.db()).unwrap();
    assert!(sheet.events.is_empty());
    assert_eq!(sheet.earlier.rows.len(), 1);
    assert!(sheet.earlier.events[0].name.contains("1st Semester"));
    fines::collect(
        a.db(),
        &FinesPayment {
            fines: vec![fine],
            amount: 50_00,
            receipt_no: "0101".into(),
            date: "2027-01-12".into(),
            received_by: None,
            session_id: None,
        },
    )
    .unwrap();
    assert_eq!(a.balance("FINES").0, 50_00);
    assert!(fines::sheet(a.db()).unwrap().earlier.rows.is_empty());

    let debt = clearance::list(a.db()).unwrap()[1].debts[0].clone();
    let mut pay = EarlierPayment {
        enrollment_id: debt.enrollment_id.unwrap(),
        amount: 100_00,
        receipt_no: "0102".into(),
        date: "2027-01-12".into(),
        received_by: None,
        session_id: None,
    };
    refused(enrollment::collect_earlier(a.db(), &pay), "owes PHP 150.00");
    pay.amount = 150_00;
    enrollment::collect_earlier(a.db(), &pay).unwrap();
    refused(enrollment::collect_earlier(a.db(), &pay), "already paid");
    // Pro rata into this semester's funds: 15.00 and 135.00.
    assert_eq!(a.balance("MF").0, 15_00);
    assert_eq!(a.balance("SA").0, 135_00);

    let note = notes::book(a.db()).unwrap().notes[0].id;
    notes::pay(
        a.db(),
        &NotePayment {
            note_id: note,
            amount: 150_00,
            receipt_no: "0103".into(),
            date: "2027-01-13".into(),
            received_by: None,
            session_id: None,
        },
    )
    .unwrap();
    assert_eq!(a.balance("SA").0, 270_00);
    assert!(clearance::list(a.db()).unwrap().iter().all(|s| s.owed == 0));
    // The member is new to this semester, so enrolling starts over.
    assert!(clearance::list(a.db()).unwrap().iter().all(|s| !s.enrolled));
    assert_eq!(who.len(), 4);
    check_health(a.db()).unwrap();
}

#[test]
fn a_closed_semester_is_read_and_printed_but_not_changed() {
    let mut a = app();
    let (who, fine) = semester(&mut a);
    let first = semesters::list(a.db()).unwrap()[0].id;
    close(&mut a, &input(a_counts(900_00)));
    // Money of the new semester stays out of the old one.
    let (bank, cash_place) = (a.place("bank"), a.place("cash_on_hand"));
    cash::transfer(
        a.db(),
        &TransferInput {
            from_location: cash_place,
            to_location: bank,
            amount: 900_00,
            date: "2027-01-12".into(),
            reference: None,
        },
    )
    .unwrap();

    semesters::view(a.db(), Some(first)).unwrap();
    a.s = settings::settings(a.conn.as_ref().unwrap()).unwrap();
    assert!(a.s.closed);
    assert_eq!(a.s.semester.term, "1");
    assert_eq!(a.balance("MF").0, 90_00);
    assert_eq!(a.balance("SA").0, 810_00);
    assert_eq!(a.cash_in("cash_on_hand"), 900_00);
    assert_eq!(a.cash_in("bank"), 0);
    let o = overview::overview(a.db(), "2027-01-12").unwrap();
    assert!(o.reminders.is_empty() && !o.can_open_balances);
    assert_eq!(enrollment::list_sessions(a.db()).unwrap().len(), 1);
    assert_eq!(fines::sheet(a.db()).unwrap().events.len(), 1);

    let no = "can be read and printed, but not changed";
    let (mf, bank, category) = (a.fund("MF"), a.place("bank"), a.s.categories[0].id);
    refused(
        cash::record_income(
            a.db(),
            &IncomeInput {
                category_id: category,
                location_id: bank,
                amount: 1_00,
                date: "2027-01-12".into(),
                reference: "x".into(),
                receipt_no: None,
                payer: None,
                shares: vec![orgfin_app::cash::Share {
                    fund_id: mf,
                    amount: 1_00,
                }],
            },
        ),
        no,
    );
    refused(fines::waive(a.db(), &[fine], "2027-01-12", "Excused"), no);
    refused(
        semesters::close(
            a.conn.as_mut().unwrap(),
            &a.store,
            &input(a_counts(0)),
            |_| Ok(()),
        ),
        "current semester first",
    );
    let store = a.store.clone();
    let mut kept = 0;
    let number = semesters::printing(a.db(), |c| {
        membership::export(c, &store, None, FileKind::Pdf, "2027-01-12", |b| {
            kept = b.len();
            Ok(())
        })
    })
    .unwrap();
    assert!(number.contains("ML") && kept > 0);
    // Printing leaves the lock on.
    refused(fines::waive(a.db(), &[fine], "2027-01-12", "Excused"), no);

    semesters::view(a.db(), None).unwrap();
    a.s = settings::settings(a.conn.as_ref().unwrap()).unwrap();
    assert!(!a.s.closed);
    assert_eq!(a.balance("PREV_SEM").0, 900_00);
    refused(semesters::view(a.db(), Some(99)), "does not exist");
    // Without the switch, the records of the closed semester are locked too.
    for sql in [
        "UPDATE fine SET missed_sign_out = 1",
        "DELETE FROM fine",
        "UPDATE fine_event SET name = 'x'",
        "INSERT INTO project (semester_id, name, created_at) VALUES (1, 'x', '2027-01-12T00:00:00Z')",
    ] {
        let e = a.db().execute(sql, []).unwrap_err().to_string();
        assert!(e.contains("That semester is closed"), "{sql}: {e}");
    }
    assert_eq!(who.len(), 4);
    fines::waive(a.db(), &[fine], "2027-01-12", "Excused").unwrap();
}

#[test]
fn a_new_academic_year_keeps_the_officers_and_gets_a_fund_for_leftovers() {
    let mut s = setup_input();
    s.semester.term = "summer".into();
    s.semester.starts_on = "2027-06-07".into();
    s.semester.ends_on = Some("2027-07-23".into());
    // Setup allows leaving this fund out.
    s.funds.retain(|f| f.code != "PREV_SEM");
    s.funds.push(FundInput {
        code: "PREV_SEM".into(),
        name: "Something else".into(),
        role: None,
        restricted: false,
    });
    let mut a = app_with(&s);
    let p = semesters::prepare(a.db(), "2027-07-23").unwrap();
    assert_eq!(p.next.academic_year.label, "2027-2028");
    assert_eq!(p.next.academic_year.starts_on, "2027-08-01");
    assert_eq!(p.next.semester.term, "1");
    let mut i = input(a_counts(0));
    i.date = "2027-07-23".into();
    i.next.academic_year = p.next.academic_year;
    i.next.semester = SemesterInput {
        term: "1".into(),
        starts_on: "2027-08-09".into(),
        ends_on: Some("2027-12-17".into()),
        enrollment_ends_on: Some("2027-08-31".into()),
    };
    // Nothing moved, so there is no entry, and it still closes.
    close(&mut a, &i);
    assert_eq!(a.s.academic_year.label, "2027-2028");
    assert_eq!(a.s.officers[0].full_name, "Alex Sample");
    assert!(a.s.funds.iter().any(|f| f.code == "PREV_SEM_LEFT"));
    assert!(a.s.funds.iter().any(|f| f.name == "Something else"));
}

#[test]
fn a_semester_needs_no_planned_end() {
    let mut s = setup_input();
    s.academic_year.ends_on = None;
    s.semester.ends_on = Some(String::new());
    let mut a = app_with(&s);
    let dates = settings::settings(a.db()).unwrap();
    assert_eq!(dates.semester.ends_on, None);
    assert_eq!(dates.academic_year.ends_on, None);

    // Nothing to compare the day with, and all four quarters are there.
    let p = semesters::prepare(a.db(), "2026-12-04").unwrap();
    assert!(!p.checks.iter().any(|c| c.title.contains("planned to end")));
    assert_eq!(p.following_year.ends_on, None);
    let long = orgfin_app::statements::statements(a.db(), "2027-07-31").unwrap();
    let last = long.periods.last().unwrap();
    assert_eq!(
        (last.label.as_str(), last.from.as_str(), last.to.as_str()),
        ("Quarter 4", "2027-05-01", "2027-07-31")
    );

    let mut next = p.next;
    next.academic_year = p.following_year;
    next.semester.term = "1".into();
    next.semester.starts_on = "2026-12-05".into();
    let id = semesters::list(a.db()).unwrap()[0].id;
    let counts = p
        .places
        .iter()
        .map(|x| Count {
            location_id: x.location_id,
            counted: x.expected,
            note: None,
        })
        .collect();
    let input = CloseInput {
        turnover: None,
        date: "2026-12-04".into(),
        by: "Alex Sample".into(),
        counts,
        next,
    };
    semesters::close(a.conn.as_mut().unwrap(), &a.store, &input, |_| Ok(())).unwrap();
    let rows = semesters::list(a.db()).unwrap();
    assert_eq!(rows[0].ends_on, None);
    // The day it was ended is the day it ended.
    assert_eq!(rows[1].ends_on.as_deref(), Some("2026-12-04"));
    semesters::view(a.db(), Some(id)).unwrap();
    let old = settings::settings(a.db()).unwrap();
    assert_eq!(old.semester.ends_on.as_deref(), Some("2026-12-04"));
}

fn roster() -> Vec<Officer> {
    [
        ("treasurer", "Noel Newcomer"),
        ("president", "Pia Successor"),
        ("adviser", "Cris Example"),
    ]
    .map(|(role, name)| Officer {
        role: role.into(),
        full_name: name.into(),
        printed_title: None,
    })
    .to_vec()
}

/// The old year had Alex Sample as Treasurer, and the new one has Noel Newcomer.
fn papers_of_an_old_year_name_its_officers(a: &mut App, old: i64) {
    let store = a.store.clone();
    semesters::view(a.db(), Some(old)).unwrap();
    let days = ("2026-08-10", DAY);
    let scf = semesters::printing(a.db(), |c| {
        let auditor = InCharge {
            auditor: Some("Dana Checker".into()),
            ..Default::default()
        };
        statements::issue(c, &store, "SCF", days, "2027-08-10", &auditor)
    })
    .unwrap();
    let data: String = a
        .db()
        .query_row(
            "SELECT data_json FROM document WHERE id = ?1",
            [scf.document_id],
            |r| r.get(0),
        )
        .unwrap();
    let d: serde_json::Value = serde_json::from_str(&data).unwrap();
    let signs = |who: &str| d["signatories"][who]["name"].as_str().unwrap().to_owned();
    assert_eq!(signs("prepared"), "Alex Sample");
    assert_eq!(signs("approved"), "Cris Example");
    assert_eq!(signs("noted"), "Prof. Eli Fixture");

    // The member list is not stored, so its PDF is compared: another name for
    // the old Treasurer changes it, and one for the new Treasurer does not.
    let list = |a: &mut App| {
        let mut pdf = Vec::new();
        let undone = semesters::printing(a.db(), |c| {
            membership::export(c, &store, None, FileKind::Pdf, "2027-08-10", |b| {
                pdf = b.to_vec();
                Err(app_common::rule("Only a look"))
            })
        });
        refused(undone, "Only a look");
        pdf
    };
    let rename = |a: &mut App, from: &str, to: &str| {
        let sql =
            "UPDATE officer SET full_name = ?2 WHERE role_key = 'treasurer' AND full_name = ?1";
        let n = semesters::printing(a.db(), |c| Ok(c.execute(sql, [from, to])?)).unwrap();
        assert_eq!(n, 1);
    };
    let before = list(a);
    rename(a, "Noel Newcomer", "Someone Else");
    assert!(list(a) == before, "the list names the new Treasurer");
    rename(a, "Someone Else", "Noel Newcomer");
    rename(a, "Alex Sample", "Another Person");
    assert!(
        list(a) != before,
        "the list does not name the old Treasurer"
    );
    rename(a, "Another Person", "Alex Sample");
    semesters::view(a.db(), None).unwrap();
}

#[test]
fn new_officers_take_over() {
    let mut a = app();
    let (who, _) = semester(&mut a);
    booklets::save(
        a.db(),
        &BookletInput {
            id: None,
            first_no: "0001".into(),
            last_no: "0050".into(),
            started_on: "2026-08-12".into(),
        },
    )
    .unwrap();
    let draft = turnover::preview(a.conn.as_ref().unwrap(), &a.store, &[], DAY).unwrap();
    assert!(draft.starts_with(b"%PDF"));
    assert!(turnover::handover(a.db()).unwrap().is_none());

    let mut i = input(a_counts(880_00));
    i.counts[0].note = Some("A 20 peso bill is missing".into());
    i.turnover = Some(roster());
    refused(
        semesters::close(a.conn.as_mut().unwrap(), &a.store, &i, |_| Ok(())),
        "with a new academic year",
    );
    i.next.academic_year = AcademicYear {
        label: "2027-2028".into(),
        starts_on: "2027-08-01".into(),
        ends_on: None,
    };
    i.next.semester.term = "1".into();
    i.next.semester.starts_on = "2027-08-09".into();
    i.next.semester.ends_on = None;
    let mut nobody = i.clone();
    nobody.turnover = Some(roster().split_off(1));
    refused(
        semesters::close(a.conn.as_mut().unwrap(), &a.store, &nobody, |_| Ok(())),
        "new Treasurer is required",
    );
    // A failed backup leaves no number behind.
    refused(
        semesters::close(a.conn.as_mut().unwrap(), &a.store, &i, |_| {
            Err(app_common::rule("The drive is full."))
        }),
        "The drive is full",
    );
    let first = semesters::list(a.db()).unwrap()[0].id;
    close(&mut a, &i);
    check_health(a.db()).unwrap();
    papers_of_an_old_year_name_its_officers(&mut a, first);

    // All of it is in one restricted fund, and the money did not move.
    assert_eq!(a.balance("PREV_ADMIN"), (900_00, 900_00));
    assert_eq!(a.balance("PREV_SEM"), (0, 0));
    assert_eq!(a.cash_in("cash_on_hand"), 900_00);
    let prev = a.fund("PREV_ADMIN");
    assert!(a.s.funds.iter().any(|f| f.id == prev && f.restricted));
    let names: Vec<&str> =
        a.s.officers
            .iter()
            .map(|o| o.full_name.as_str())
            .filter(|n| !n.is_empty())
            .collect();
    assert_eq!(names, ["Noel Newcomer", "Pia Successor", "Cris Example"]);

    // The report names the old and the new officers, and nobody who owes.
    let rows = semesters::list(a.db()).unwrap();
    let paper = rows[1].closing.as_ref().unwrap().turnover.as_ref().unwrap();
    assert_eq!(paper.number, "ORGFIN-SCS-TR-AY2627-001");
    let (data, kind): (String, String) = a
        .db()
        .query_row(
            "SELECT data_json, doc_type FROM document WHERE id = ?1",
            [paper.document_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(kind, "TR");
    let d: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(d["signatories"]["from"]["name"], "Alex Sample");
    assert_eq!(d["signatories"]["to"]["name"], "Noel Newcomer");
    assert_eq!(d["signatories"]["to"]["title"], "SCS Treasurer");
    assert_eq!(d["total"], "PHP 900.00");
    assert_eq!(d["places"][1]["found"], "PHP 880.00");
    assert_eq!(d["places"][1]["difference"], "PHP 20.00 short");
    assert_eq!(d["owed"][0]["count"], 1);
    assert_eq!(d["owed"][0]["amount"], "PHP 150.00");
    assert_eq!(d["allOwed"], "PHP 350.00");
    assert_eq!(d["booklets"][0]["next"], "0005");
    assert_eq!(d["open"].as_array().unwrap().len(), 0);
    assert!(!data.contains("Cruz") && !data.contains("Dizon"));
    let (_, _, pdf) =
        documents::document_pdf(a.conn.as_ref().unwrap(), &a.store, paper.document_id).unwrap();
    if let Ok(dir) = std::env::var("ORGFIN_PDF_DIR") {
        std::fs::write(format!("{dir}/turnover.pdf"), pdf).unwrap();
        std::fs::write(format!("{dir}/turnover-draft.pdf"), draft).unwrap();
    }

    // Undoing an old entry takes it from the same fund.
    let first: i64 = a
        .db()
        .query_row("SELECT MIN(entry_id) FROM collection_receipt", [], |r| {
            r.get(0)
        })
        .unwrap();
    cash::reverse(
        a.db(),
        first,
        "2027-08-10",
        "Counted twice",
        "Noel Newcomer",
    )
    .unwrap();
    assert_eq!(a.balance("PREV_ADMIN").0, 600_00);
    assert_eq!(clearance::list(a.db()).unwrap()[2].member_id, who[2]);

    // The new Treasurer makes the books theirs.
    let left = |a: &mut App| {
        overview::overview(a.db(), "2027-08-10")
            .unwrap()
            .reminders
            .iter()
            .any(|r| r.page == "semesters")
    };
    let h = turnover::handover(a.db()).unwrap().unwrap();
    assert_eq!(h.to, "Noel Newcomer");
    assert!(!h.passphrase && !h.sign_in && !h.backup && left(&mut a));
    let to = a.store.dir.join("next.orgfin");
    backup::create(a.conn.as_ref().unwrap(), &a.store, PASS, "manual", &to).unwrap();
    assert!(turnover::handover(a.db()).unwrap().unwrap().backup);
    for done in [turnover::PASSPHRASE, turnover::SIGN_IN] {
        app_common::audit(a.db(), done, "login", None, None, None).unwrap();
    }
    // That backup still opens with the old passphrase.
    let h = turnover::handover(a.db()).unwrap().unwrap();
    assert!(h.passphrase && h.sign_in && !h.backup && left(&mut a));
    turnover::finish(a.db(), "2027-08-10").unwrap();
    assert!(!left(&mut a));
    refused(turnover::finish(a.db(), "2027-08-10"), "no turnover");
}

#[test]
fn deadlines_come_from_the_records() {
    let mut a = app();
    semester(&mut a);
    let kinds = |a: &mut App, day: &str| -> Vec<(&'static str, String, bool)> {
        calendar::deadlines(a.db(), day)
            .unwrap()
            .into_iter()
            .map(|d| (d.kind, d.date, d.overdue))
            .collect()
    };
    let meeting = Meeting {
        id: None,
        name: "2nd General Assembly, main hall".into(),
        date: "2026-09-02".into(),
        note: Some("Bring the passbook".into()),
    };
    let id = calendar::save_meeting(a.db(), &meeting).unwrap();
    let all = kinds(&mut a, "2026-08-27");
    let of = |kind: &str| all.iter().find(|d| d.0 == kind).cloned();
    assert_eq!(of("enrollment").unwrap().1, "2026-08-31");
    assert_eq!(
        of("deposit").unwrap(),
        ("deposit", "2026-09-01".into(), false)
    );
    assert_eq!(of("meeting").unwrap().1, "2026-09-02");
    assert_eq!(of("notes").unwrap().1, "2027-02-01");
    assert!(of("close").is_some());
    let o = overview::overview(a.db(), "2026-08-27").unwrap();
    assert!(o.reminders.is_empty(), "{:?}", o.reminders);
    let week: Vec<_> = o.week.iter().map(|d| d.kind).collect();
    assert_eq!(week, ["enrollment", "deposit", "meeting"]);
    assert_eq!(o.week[2].id, Some(id));

    // Late: the cash, and then the note.
    assert!(kinds(&mut a, "2026-09-05").contains(&("deposit", "2026-09-01".into(), true)));
    let o = overview::overview(a.db(), "2027-02-02").unwrap();
    let note = o.reminders.iter().find(|r| r.page == "notes").unwrap();
    assert!(note.text.contains("Cruz") && note.text.contains("overdue"));
    assert!(note.id.is_some());
    // Settled is off the calendar.
    let sum = a.cash_in("cash_on_hand");
    let (bank, hand) = (a.place("bank"), a.place("cash_on_hand"));
    cash::transfer(
        a.db(),
        &TransferInput {
            date: "2026-09-05".into(),
            from_location: hand,
            to_location: bank,
            amount: sum,
            reference: Some("Slip 1".into()),
        },
    )
    .unwrap();
    assert!(!kinds(&mut a, "2026-09-06").iter().any(|d| d.0 == "deposit"));

    // The file for a phone names nobody and leaves the note out.
    let (ics, n) = calendar::ics(a.db(), "2026-08-27").unwrap();
    assert_eq!(n, ics.matches("BEGIN:VEVENT").count());
    assert!(ics.contains("SUMMARY:SCS: 2nd General Assembly\\, main hall\r\n"));
    assert!(ics.contains("SUMMARY:SCS: Promissory note due\\, PHP 150.00\r\n"));
    assert!(ics.contains("DTSTART;VALUE=DATE:20260831\r\nDTEND;VALUE=DATE:20260901\r\n"));
    assert!(!ics.contains("Cruz") && !ics.contains("passbook"));
    if let Ok(dir) = std::env::var("ORGFIN_PDF_DIR") {
        std::fs::write(format!("{dir}/deadlines.ics"), &ics).unwrap();
    }

    let moved = Meeting {
        id: Some(id),
        date: "2026-09-09".into(),
        ..meeting
    };
    calendar::save_meeting(a.db(), &moved).unwrap();
    assert!(kinds(&mut a, "2026-09-05").contains(&("meeting", "2026-09-09".into(), false)));
    calendar::remove_meeting(a.db(), id).unwrap();
    refused(calendar::remove_meeting(a.db(), id), "not on the calendar");
    refused(
        calendar::save_meeting(
            a.db(),
            &Meeting {
                id: None,
                name: " ".into(),
                date: "2026-09-09".into(),
                note: None,
            },
        ),
        "is required",
    );
}
