// SPDX-License-Identifier: GPL-3.0-or-later
//! Promissory notes: writing one for a fee balance or for fines, printing it,
//! and recording its payment.
//!
//! A note is a promise, so issuing one moves no money. It is paid in full
//! with one receipt. On time, the money goes where the fee or the fines would
//! have gone; late, all of it goes to the Overdue Promissory Payment Fund.

use std::collections::HashMap;

use orgfin_db::postings::{self, Collection, FeeNote, FinesNote, Pay};
use orgfin_db::rules;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::booklets::suggest_anywhere;
use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, semester_label, Res,
};
use crate::documents::{self, letterhead, signatory, Issued};
use crate::enrollment::{full_name, receipt_rows, running, year_label, ReceiptRow};
use crate::fines::{member_name, owed};
use crate::store::Store;
use crate::text::{in_words, long_date, php, quantity};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: i64,
    /// `fee` or `fines`.
    pub kind: String,
    pub member_id: i64,
    pub student_id: Option<String>,
    pub name: String,
    pub year_level: Option<String>,
    pub course: Option<String>,
    pub amount: i64,
    pub issued_on: String,
    pub due_on: String,
    /// `open`, `paid` or `void`.
    pub status: String,
    pub reason: Option<String>,
    pub explanation: Option<String>,
    pub approved_by: Option<String>,
    /// Events of the fines on it.
    pub events: Vec<String>,
    /// From the books kept before OrgFin, with its number there.
    pub imported: bool,
    pub reference: Option<String>,
    pub document_id: Option<i64>,
    pub number: Option<String>,
    pub paid_on: Option<String>,
    pub receipt_no: Option<String>,
    pub voided_on: Option<String>,
    pub void_reason: Option<String>,
}

/// The semester's rules for fee notes, and how much of the limit is used.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// Entered by the treasurer. The limit is a part of it.
    pub expected_members: Option<i64>,
    pub cap_bp: i64,
    pub cap: Option<i64>,
    /// Fee notes issued this semester, void ones not counted.
    pub used: i64,
    pub minimum_bp: i64,
    pub term_months: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesBook {
    /// Unpaid first, by the promised date; then the rest, newest first.
    pub notes: Vec<Note>,
    /// Receipts that paid notes, newest first.
    pub receipts: Vec<ReceiptRow>,
    /// Follows the last receipt of a note.
    pub next_receipt_no: Option<String>,
    pub policy: Policy,
}

pub fn policy(conn: &Connection) -> Res<Policy> {
    let sem = open_semester(conn)?;
    Ok(conn.query_row(
        "SELECT expected_members, pn_cap_bp, pn_min_payment_bp, pn_term_months,
                (SELECT COUNT(*) FROM promissory_note
                  WHERE semester_id = s.id AND kind = 'fee' AND imported = 0 AND status <> 'void')
           FROM semester s WHERE id = ?1",
        [sem.id],
        |r| {
            let expected: Option<i64> = r.get(0)?;
            let cap_bp = r.get(1)?;
            Ok(Policy {
                expected_members: expected,
                cap_bp,
                cap: expected.map(|n| n * cap_bp / 10_000),
                minimum_bp: r.get(2)?,
                term_months: r.get(3)?,
                used: r.get(4)?,
            })
        },
    )?)
}

/// How many members are expected this semester, which sets the note limit.
pub fn set_expected_members(conn: &mut Connection, expected: i64) -> Res<()> {
    if !(1..=100_000).contains(&expected) {
        return Err(rule("Enter how many members you expect, at least 1."));
    }
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let before = policy(&tx)?.expected_members;
    tx.execute(
        "UPDATE semester SET expected_members = ?1 WHERE id = ?2",
        [expected, sem.id],
    )?;
    audit(
        &tx,
        "set_expected_members",
        "semester",
        Some(sem.id),
        Some(json!(before)),
        Some(json!(expected)),
    )?;
    tx.commit()?;
    Ok(())
}

pub fn book(conn: &Connection) -> Res<NotesBook> {
    let sem = open_semester(conn)?;
    let mut events: HashMap<i64, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT pf.promissory_note_id, e.name FROM promissory_note_fine pf
           JOIN fine f ON f.id = pf.fine_id JOIN fine_event e ON e.id = f.fine_event_id
          ORDER BY e.held_on, e.id",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
        let (note, event) = row?;
        events.entry(note).or_default().push(event);
    }
    let notes = conn
        .prepare(
            "SELECT n.id, n.kind, n.member_id, m.student_id, m.last_name, m.first_name, m.middle_name, m.suffix,
                    m.year_level, n.amount, n.issued_on, n.due_on, n.status, n.reason, n.explanation,
                    n.approved_by, n.imported, n.import_reference, n.document_id, d.number,
                    c.receipt_date, c.receipt_no, n.voided_on, n.void_reason,
                    (SELECT name FROM course WHERE id = m.course_id)
               FROM promissory_note n JOIN member m ON m.id = n.member_id
               LEFT JOIN document d ON d.id = n.document_id
               LEFT JOIN payment p ON p.promissory_note_id = n.id AND p.voids_payment_id IS NULL
                     AND NOT EXISTS (SELECT 1 FROM payment v WHERE v.voids_payment_id = p.id)
               LEFT JOIN collection_receipt c ON c.entry_id = p.entry_id
              ORDER BY n.status <> 'open', CASE WHEN n.status = 'open' THEN n.due_on END, n.id DESC",
        )?
        .query_map([], |r| {
            let (last, first): (String, String) = (r.get(4)?, r.get(5)?);
            let (middle, suffix): (Option<String>, Option<String>) = (r.get(6)?, r.get(7)?);
            let id = r.get(0)?;
            Ok(Note {
                id,
                kind: r.get(1)?,
                member_id: r.get(2)?,
                student_id: r.get(3)?,
                name: full_name(&last, &first, middle.as_deref(), suffix.as_deref()),
                year_level: r.get(8)?,
                amount: r.get(9)?,
                issued_on: r.get(10)?,
                due_on: r.get(11)?,
                status: r.get(12)?,
                reason: r.get(13)?,
                explanation: r.get(14)?,
                approved_by: r.get(15)?,
                events: events.remove(&id).unwrap_or_default(),
                imported: r.get(16)?,
                reference: r.get(17)?,
                document_id: r.get(18)?,
                number: r.get(19)?,
                paid_on: r.get(20)?,
                receipt_no: r.get(21)?,
                voided_on: r.get(22)?,
                void_reason: r.get(23)?,
                course: r.get(24)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let receipts = receipt_rows(
        conn,
        "c.semester_id = ?1 AND EXISTS (SELECT 1 FROM payment p
                                         WHERE p.entry_id = c.entry_id AND p.promissory_note_id IS NOT NULL)",
        sem.id,
    )?;
    Ok(NotesBook {
        notes,
        next_receipt_no: suggest_anywhere(
            conn,
            receipts
                .iter()
                .find(|r| r.status != "reversed")
                .map(|r| r.receipt_no.as_str()),
        )?,
        receipts,
        policy: policy(conn)?,
    })
}

// ---------------------------------------------------------------------------
// Issuing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteInput {
    pub member_id: i64,
    /// Fines of the member to promise. Empty for a note on the fee balance.
    pub fines: Vec<i64>,
    pub issued_on: String,
    /// Left out: the policy's term after issuing.
    pub due_on: Option<String>,
    /// `hardship`, `pending_disbursement` or `emergency`.
    pub reason: String,
    pub explanation: String,
    pub documents_verified: bool,
    pub approved_by: String,
}

fn reason_label(reason: &str) -> Res<&'static str> {
    match reason {
        "hardship" => Ok("Financial hardship"),
        "pending_disbursement" => Ok("Confirmed pending disbursement"),
        "emergency" => Ok("Special emergency"),
        _ => Err(rule("Choose the reason for the note.")),
    }
}

/// Writes a note for everything the member still owes on the fee, or for the
/// chosen fines, and prints it. Nothing is kept if any step fails.
pub fn issue(conn: &mut Connection, store: &Store, input: &NoteInput) -> Res<Issued> {
    let reason = reason_label(&input.reason)?;
    let explanation = required("The explanation", &input.explanation)?;
    let approved_by = required("Who approved it", &input.approved_by)?;
    parse_date("The note's date", &input.issued_on)?;
    let due_on = clean(&input.due_on);
    if let Some(due) = &due_on {
        check_order(
            "The note's date",
            &input.issued_on,
            "The promised date",
            due,
        )?;
    }
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let name = member_name(&tx, input.member_id)?;
    let kind = if input.fines.is_empty() {
        "fee"
    } else {
        "fines"
    };
    let open: Option<i64> = tx
        .query_row(
            "SELECT amount FROM promissory_note WHERE member_id = ?1 AND kind = ?2 AND status = 'open'",
            params![input.member_id, kind],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(amount) = open {
        return Err(rule(format!(
            "{name} still has an unpaid promissory note for {}. That one has to be paid first.",
            php(amount)
        )));
    }
    let mut facts: Vec<Value> = Vec::new();
    let id = if kind == "fee" {
        let (enrollment, enrolled_on, charged, paid) = check_fee(&tx, sem.id, input, &name)?;
        check_order(
            "The enrollment",
            &enrolled_on,
            "The note's date",
            &input.issued_on,
        )?;
        facts.push(json!(["Fees this semester", php(charged)]));
        facts.push(json!(["Already paid", php(paid)]));
        postings::issue_fee_note(
            &tx,
            &FeeNote {
                enrollment_id: enrollment,
                issued_on: &input.issued_on,
                due_on: due_on.as_deref(),
                reason: &input.reason,
                explanation: Some(&explanation),
                documents_verified: input.documents_verified,
                approved_by: &approved_by,
            },
            &now(),
        )?
    } else {
        for o in owed(&tx, &input.fines)? {
            if o.member != input.member_id {
                return Err(rule(format!("These are not the fines of {name}.")));
            }
            check_order("The event", &o.date, "The note's date", &input.issued_on)?;
            facts.push(json!([
                format!("{}, {}", o.event, long_date(&o.date)),
                php(o.amount)
            ]));
        }
        postings::issue_fines_note(
            &tx,
            &FinesNote {
                semester_id: sem.id,
                fines: &input.fines,
                issued_on: &input.issued_on,
                due_on: due_on.as_deref(),
                reason: &input.reason,
                explanation: Some(&explanation),
                documents_verified: input.documents_verified,
                approved_by: &approved_by,
            },
            &now(),
        )?
    };
    let (amount, due): (i64, String) = tx.query_row(
        "SELECT amount, due_on FROM promissory_note WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let doc_type = if kind == "fee" { "PN" } else { "PNF" };
    let doc = documents::issue(
        &tx,
        store,
        doc_type,
        &sem,
        &input.issued_on,
        None,
        |number| {
            let mut data = person(&tx, input.member_id)?;
            data["number"] = json!(number);
            data["date"] = json!(long_date(&input.issued_on));
            data["semester"] = json!(semester_label(&tx, &sem)?);
            data["purpose"] = json!(if kind == "fee" {
                "the rest of the membership fees"
            } else {
                "fines from the activities listed below"
            });
            data["facts"] = json!(facts);
            data["amount"] = json!(php(amount));
            data["centavos"] = json!(amount);
            data["words"] = json!(in_words(amount));
            data["due"] = json!(long_date(&due));
            data["reason"] = json!(reason);
            data["explanation"] = json!(explanation);
            data["documentsVerified"] = json!(input.documents_verified);
            data["received"] = signatory(&tx, "treasurer", &None)?;
            data["approved"] = approver(&tx, &approved_by)?;
            data["letterhead"] = full_page(&tx)?;
            Ok(data)
        },
    )?;
    tx.execute(
        "UPDATE promissory_note SET document_id = ?1 WHERE id = ?2",
        [doc.document_id, id],
    )?;
    // The explanation can be personal, so the permanent log leaves it out.
    audit(
        &tx,
        "issue_note",
        "promissory_note",
        Some(id),
        None,
        Some(json!({
            "number": doc.number, "kind": kind, "amount": amount, "issuedOn": input.issued_on,
            "dueOn": due, "fines": input.fines, "approvedBy": approved_by,
        })),
    )?;
    tx.commit()?;
    Ok(doc)
}

/// What a fee note needs, said in pesos before the ledger checks it again.
/// Returns the enrollment, its date, the charge, and what is paid.
fn check_fee(
    conn: &Connection,
    semester: i64,
    input: &NoteInput,
    name: &str,
) -> Res<(i64, String, i64, i64)> {
    let found: Option<(i64, String, i64, i64)> = conn
        .query_row(
            "SELECT e.id, e.enrolled_on, b.charged, b.paid FROM enrollment e
               JOIN enrollment_balance b ON b.enrollment_id = e.id
              WHERE e.semester_id = ?1 AND e.member_id = ?2 AND b.paid > 0",
            [semester, input.member_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let (enrollment, enrolled_on, charged, paid) = found.ok_or_else(|| {
        rule(format!(
            "{name} has not paid anything this semester. Record the first payment in Enrollment, then write the note."
        ))
    })?;
    if paid >= charged {
        return Err(rule(format!("{name} has already paid in full.")));
    }
    let p = policy(conn)?;
    let least = rules::min_share(charged, p.minimum_bp);
    if paid < least {
        return Err(rule(format!(
            "{name} has paid {}. A promissory note needs at least {}, {}% of {}.",
            php(paid),
            php(least),
            quantity(p.minimum_bp * 10),
            php(charged)
        )));
    }
    let cap = p.cap.ok_or_else(|| {
        rule("Enter how many members you expect first. It sets the limit on notes.")
    })?;
    if p.used >= cap {
        return Err(rule(format!(
            "All {cap} promissory notes allowed this semester are used, {}% of {} expected members.",
            quantity(p.cap_bp * 10),
            p.expected_members.unwrap_or_default()
        )));
    }
    Ok((enrollment, enrolled_on, charged, paid))
}

/// A member as a document names them.
pub(crate) fn person(conn: &Connection, member: i64) -> Res<Value> {
    conn.query_row(
        "SELECT m.first_name, m.middle_name, m.last_name, m.suffix, m.student_id, m.year_level,
                COALESCE(t.name, m.track), COALESCE(c.full_name, c.name)
           FROM member m LEFT JOIN course c ON c.id = m.course_id LEFT JOIN track t ON t.id = m.track_id
          WHERE m.id = ?1",
        [member],
        |r| {
            let mut name: String = r.get(0)?;
            if let Some(c) = r.get::<_, Option<String>>(1)?.and_then(|m| m.trim().chars().next()) {
                name.push_str(&format!(" {}.", c.to_uppercase()));
            }
            name.push_str(&format!(" {}", r.get::<_, String>(2)?));
            if let Some(s) = r.get::<_, Option<String>>(3)? {
                name.push_str(&format!(" {s}"));
            }
            let level: Option<String> = r.get(5)?;
            Ok(json!({
                "memberId": member,
                "name": name,
                "studentId": r.get::<_, Option<String>>(4)?,
                "year": level.as_deref().map(|l| year_label(Some(l))),
                "course": r.get::<_, Option<String>>(7)?,
                "track": r.get::<_, Option<String>>(6)?,
            }))
        },
    )
    .optional()?
    .ok_or_else(|| rule("That member does not exist."))
}

/// The approver with their office, when they hold one.
fn approver(conn: &Connection, name: &str) -> Res<Value> {
    let title: Option<String> = conn
        .query_row(
            "SELECT COALESCE(o.printed_title, g.short_code || ' ' || k.title)
               FROM officer o JOIN officer_role k ON k.key = o.role_key JOIN org g
               JOIN semester s ON s.academic_year_id = o.academic_year_id AND s.status = 'open'
              WHERE o.full_name = ?1 COLLATE NOCASE ORDER BY k.sort_order LIMIT 1",
            [name],
            |r| r.get(0),
        )
        .optional()?;
    Ok(json!({ "name": name, "title": title.unwrap_or_else(|| "Approving officer".to_owned()) }))
}

/// The letterhead for documents that never fit the half page some vouchers
/// are printed on.
pub(crate) fn full_page(conn: &Connection) -> Res<Value> {
    let mut head = letterhead(conn)?;
    head["page"]["halfPage"] = json!(false);
    Ok(head)
}

// ---------------------------------------------------------------------------
// Paying and undoing
// ---------------------------------------------------------------------------

struct Found {
    member: i64,
    amount: i64,
    issued_on: String,
    status: String,
    document: Option<i64>,
}

fn find(conn: &Connection, id: i64) -> Res<Found> {
    conn.query_row(
        "SELECT member_id, amount, issued_on, status, document_id FROM promissory_note WHERE id = ?1",
        [id],
        |r| {
            Ok(Found {
                member: r.get(0)?,
                amount: r.get(1)?,
                issued_on: r.get(2)?,
                status: r.get(3)?,
                document: r.get(4)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| rule("That promissory note does not exist."))
}

fn check_open(n: &Found) -> Res<()> {
    match n.status.as_str() {
        "open" => Ok(()),
        "paid" => Err(rule("This promissory note is already paid.")),
        _ => Err(rule("This promissory note is void.")),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    pub fund: String,
    pub amount: i64,
}

/// The funds a payment on this date would go to. Writes nothing.
pub fn route(conn: &mut Connection, id: i64, date: &str) -> Res<Vec<Route>> {
    parse_date("The date", date)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    check_open(&find(&tx, id)?)?;
    postings::note_route(&tx, id, date, sem.id)?
        .into_iter()
        .map(|(fund, amount)| {
            Ok(Route {
                fund: tx.query_row("SELECT name FROM fund WHERE id = ?1", [fund], |r| r.get(0))?,
                amount,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotePayment {
    pub note_id: i64,
    /// What was received, checked against the note.
    pub amount: i64,
    pub receipt_no: String,
    pub date: String,
    pub received_by: Option<String>,
    /// The running session whose cash box the money went into.
    #[serde(default)]
    pub session_id: Option<i64>,
}

pub fn pay(conn: &mut Connection, input: &NotePayment) -> Res<i64> {
    let receipt_no = required("The receipt number", &input.receipt_no)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let n = find(&tx, input.note_id)?;
    check_open(&n)?;
    check_order("The note", &n.issued_on, "The date", &input.date)?;
    if n.amount != input.amount {
        return Err(rule(format!(
            "A promissory note is paid in full, once. This one is for {}, not {}.",
            php(n.amount),
            php(input.amount)
        )));
    }
    if let Some(s) = input.session_id {
        running(&tx, s, &input.date)?;
    }
    let category = tx
        .query_row(
            "SELECT id FROM income_category WHERE code = 'PROMISSORY'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let entry = postings::record_collection(
        &tx,
        &Collection {
            semester_id: sem.id,
            date: &input.date,
            receipt_no: &receipt_no,
            payer_member_id: Some(n.member),
            payer_name: &member_name(&tx, n.member)?,
            received_by: clean(&input.received_by).as_deref(),
            session_id: input.session_id,
            category_id: category,
            items: vec![Pay::Note(input.note_id)],
        },
        &now(),
    )?;
    audit(
        &tx,
        "pay_note",
        "journal_entry",
        Some(entry),
        None,
        Some(serde_json::to_value(input)?),
    )?;
    tx.commit()?;
    Ok(entry)
}

/// Undoes the receipt of a note. The note is unpaid again.
pub fn undo(conn: &mut Connection, entry: i64, date: &str, reason: &str, by: &str) -> Res<i64> {
    let reason = required("A reason", reason)?;
    let by = required("Who recorded it", by)?;
    let tx = conn.transaction()?;
    let (paid_on, status): (String, String) = tx
        .query_row(
            "SELECT receipt_date, status FROM collection_receipt_audit c
              WHERE entry_id = ?1 AND EXISTS (SELECT 1 FROM payment p
                                               WHERE p.entry_id = c.entry_id AND p.promissory_note_id IS NOT NULL)",
            [entry],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That is not a receipt for a promissory note."))?;
    if status == "reversed" {
        return Err(rule("That receipt was already undone."));
    }
    check_order("The receipt", &paid_on, "The date", date)?;
    // The note becomes unpaid again, and a member can owe only one new note
    // of a kind.
    let newer: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM payment p JOIN promissory_note n ON n.id = p.promissory_note_id
                          JOIN promissory_note o ON o.member_id = n.member_id AND o.kind = n.kind
                         WHERE p.entry_id = ?1 AND n.imported = 0 AND o.imported = 0
                           AND o.id <> n.id AND o.status = 'open')",
        [entry],
        |r| r.get(0),
    )?;
    if newer {
        return Err(rule(
            "The member has signed another promissory note since. Void that one before undoing this receipt.",
        ));
    }
    let id = postings::reverse_entry(&tx, entry, date, &reason, &by, &now())?;
    audit(
        &tx,
        "undo_note_payment",
        "journal_entry",
        Some(entry),
        None,
        Some(json!({ "reversal": id, "reason": reason, "recordedBy": by })),
    )?;
    tx.commit()?;
    Ok(id)
}

/// Voids an unpaid note. The fee balance or the fines on it are owed as
/// before, and the printed note stays on file marked void.
pub fn void(conn: &mut Connection, id: i64, date: &str, reason: &str) -> Res<()> {
    let reason = required("A reason", reason)?;
    let tx = conn.transaction()?;
    let n = find(&tx, id)?;
    check_open(&n)?;
    check_order("The note", &n.issued_on, "The date", date)?;
    tx.execute(
        "UPDATE promissory_note SET status = 'void', voided_on = ?1, void_reason = ?2 WHERE id = ?3",
        params![date, reason, id],
    )?;
    if let Some(document) = n.document {
        tx.execute(
            "UPDATE document SET status = 'void', voided_on = ?1, void_reason = ?2 WHERE id = ?3",
            params![date, reason, document],
        )?;
    }
    audit(
        &tx,
        "void_note",
        "promissory_note",
        Some(id),
        None,
        Some(json!({ "date": date, "reason": reason })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Refuses to change what an enrollment receipt paid while a note stands on
/// the rest of the same fee: the note's amount was worked out from it.
pub(crate) fn check_no_note_after(conn: &Connection, entry: i64) -> Res<()> {
    let note: Option<(String, Option<String>, i64)> = conn
        .query_row(
            "SELECT n.status, d.number, n.amount FROM payment p
               JOIN promissory_note n ON n.enrollment_id = p.enrollment_id AND n.status <> 'void'
               LEFT JOIN document d ON d.id = n.document_id
              WHERE p.entry_id = ?1 LIMIT 1",
            [entry],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((status, number, amount)) = note else {
        return Ok(());
    };
    Err(rule(format!(
        "The promissory note {} for {} was written from this payment. {} on the Promissory notes page first.",
        number.unwrap_or_default(),
        php(amount),
        if status == "paid" {
            "Undo the note's receipt and void the note"
        } else {
            "Void it"
        }
    )))
}

/// The unpaid fee note of an enrollment, if there is one.
pub(crate) fn open_fee_note(conn: &Connection, enrollment: i64) -> Res<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT amount FROM promissory_note WHERE enrollment_id = ?1 AND status = 'open'",
            [enrollment],
            |r| r.get(0),
        )
        .optional()?)
}
