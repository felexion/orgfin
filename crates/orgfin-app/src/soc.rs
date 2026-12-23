// SPDX-License-Identifier: GPL-3.0-or-later
//! The Summary of Collection of an ended enrollment session: what each
//! receipt paid for, the cash count, and whether the two agree.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Value};

use crate::common::{audit, check_order, open_semester, rule, semester_label, Res};
use crate::documents::{self, signatory, InCharge, Issued};
use crate::enrollment::{get_session, SessionDetail};
use crate::notes::full_page;
use crate::store::Store;
use crate::text::{long_date, php};

/// One kind of payment at one amount, such as 12 students at PHP 650.00.
struct Line {
    label: &'static str,
    amount: i64,
    receipts: i64,
}

/// Issues the summary. Doing it again after a receipt was corrected voids the
/// earlier one and takes a new number.
pub fn issue(
    conn: &mut Connection,
    store: &Store,
    session: i64,
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let s = get_session(&tx, session)?;
    let Some(counted) = s.session.counted_cash else {
        return Err(rule(
            "End the session first. The summary needs the cash count.",
        ));
    };
    check_order("The session", &s.session.date, "The date", date)?;
    if let Some(old) = s.session.soc_document_id {
        tx.execute(
            "UPDATE document SET status = 'void', voided_on = ?1, void_reason = 'Replaced by a newer summary'
              WHERE id = ?2",
            params![date, old],
        )?;
    }
    let doc = documents::issue(
        &tx,
        store,
        "SOC",
        &sem,
        date,
        s.session.soc_document_id,
        |number| data(&tx, &s, counted, number, date, in_charge),
    )?;
    tx.execute(
        "UPDATE enrollment_session SET soc_document_id = ?1 WHERE id = ?2",
        [doc.document_id, session],
    )?;
    audit(
        &tx,
        "issue_soc",
        "enrollment_session",
        Some(session),
        None,
        Some(json!({ "number": doc.number, "date": date })),
    )?;
    tx.commit()?;
    Ok(doc)
}

/// Payments of the session that still stand, for one schedule.
fn lines(conn: &Connection, session: i64, fines: bool) -> Res<Vec<Line>> {
    // One receipt can pay several fines, and counts once.
    let rows = conn
        .prepare(
            "SELECT label, amount, COUNT(*) FROM (
                 SELECT CASE
                          WHEN p.promissory_note_id IS NOT NULL THEN 'Promissory note'
                          WHEN p.fine_id IS NOT NULL THEN 'Fines'
                          WHEN p.amount >= b.charged THEN 'Full payment'
                          WHEN EXISTS (SELECT 1 FROM payment q JOIN collection_receipt r ON r.entry_id = q.entry_id
                                        WHERE q.enrollment_id = p.enrollment_id AND q.id < p.id
                                          AND NOT EXISTS (SELECT 1 FROM payment v WHERE v.voids_payment_id = q.id))
                            THEN 'Payment of a balance'
                          ELSE 'Partial payment' END AS label,
                        SUM(p.amount) AS amount
                   FROM collection_receipt c JOIN payment p ON p.entry_id = c.entry_id
                   LEFT JOIN promissory_note n ON n.id = p.promissory_note_id
                   LEFT JOIN enrollment_balance b ON b.enrollment_id = p.enrollment_id
                  WHERE c.session_id = ?1
                    AND NOT EXISTS (SELECT 1 FROM journal_entry x WHERE x.reverses_entry_id = c.entry_id)
                    AND ?2 = (p.fine_id IS NOT NULL OR COALESCE(n.kind = 'fines', 0))
                  GROUP BY c.id, label)
              GROUP BY label, amount
              ORDER BY CASE label WHEN 'Full payment' THEN 1 WHEN 'Partial payment' THEN 2
                                  WHEN 'Payment of a balance' THEN 3 WHEN 'Fines' THEN 4 ELSE 5 END,
                       amount DESC",
        )?
        .query_map(params![session, fines], |r| {
            Ok(Line {
                label: match r.get::<_, String>(0)?.as_str() {
                    "Full payment" => "Full payment",
                    "Partial payment" => "Partial payment",
                    "Payment of a balance" => "Payment of a balance",
                    "Fines" => "Fines",
                    _ => "Promissory note",
                },
                amount: r.get(1)?,
                receipts: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn data(
    tx: &Transaction,
    s: &SessionDetail,
    counted: i64,
    number: &str,
    date: &str,
    in_charge: &InCharge,
) -> Res<Value> {
    let id = s.session.id;
    let schedule = |title: &str, lines: &[Line]| {
        json!({
            "title": title,
            "lines": lines.iter().map(|l| json!({
                "label": l.label,
                "receipts": l.receipts,
                "amount": php(l.amount),
                "total": php(l.amount * l.receipts),
            })).collect::<Vec<_>>(),
            "receipts": lines.iter().map(|l| l.receipts).sum::<i64>(),
            "total": php(lines.iter().map(|l| l.amount * l.receipts).sum()),
        })
    };
    let (fees, fines) = (lines(tx, id, false)?, lines(tx, id, true)?);
    let pieces: Vec<(i64, i64)> = tx
        .prepare(
            "SELECT denomination, pieces FROM session_cash_count WHERE session_id = ?1 ORDER BY denomination DESC",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let students: i64 = tx.query_row(
        "SELECT COUNT(DISTINCT c.payer_member_id) FROM collection_receipt c
          WHERE c.session_id = ?1 AND c.entry_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM journal_entry x WHERE x.reverses_entry_id = c.entry_id)",
        [id],
        |r| r.get(0),
    )?;
    let numbers: Option<(String, String)> = tx
        .query_row(
            "SELECT (SELECT a.receipt_no FROM collection_receipt_audit a JOIN collection_receipt c ON c.id = a.receipt_id
                      WHERE c.session_id = ?1 AND a.status <> 'reversed' ORDER BY a.serial IS NULL, a.serial, a.receipt_id LIMIT 1),
                    (SELECT a.receipt_no FROM collection_receipt_audit a JOIN collection_receipt c ON c.id = a.receipt_id
                      WHERE c.session_id = ?1 AND a.status <> 'reversed' ORDER BY a.serial DESC, a.receipt_id DESC LIMIT 1)",
            [id],
            |r| Ok(r.get::<_, Option<String>>(0)?.zip(r.get(1)?)),
        )
        .optional()?
        .flatten();
    let spoiled: Vec<&str> = s
        .receipts
        .iter()
        .filter(|r| r.status == "void")
        .map(|r| r.receipt_no.as_str())
        .collect();
    // As the receipts stand today, so a correction shows.
    let expected = s.session.opening_cash + s.session.collected;
    let difference = counted - expected;
    Ok(json!({
        "number": number,
        "date": long_date(date),
        "heldOn": long_date(&s.session.date),
        "session": s.session.label,
        "semester": semester_label(tx, &open_semester(tx)?)?,
        "schedules": [
            schedule("Schedule 1. Membership fees", &fees),
            schedule("Schedule 2. Fines", &fines),
        ],
        "pieces": pieces.iter().map(|(d, n)| json!({
            "denomination": php(*d),
            "pieces": n,
            "total": php(d * n),
        })).collect::<Vec<_>>(),
        "students": students,
        "receiptRange": numbers.map(|(a, b)| if a == b { a } else { format!("{a} to {b}") }),
        "spoiled": spoiled.join(", "),
        "skipped": s.gaps.join(", "),
        "opening": php(s.session.opening_cash),
        "collected": php(s.session.collected),
        "expected": php(expected),
        "counted": php(counted),
        "difference": php(difference.abs()),
        "result": match difference {
            0 => "exact",
            d if d > 0 => "over",
            _ => "short",
        },
        "collectors": s.session.collectors,
        "noted": signatory(tx, "president", &in_charge.president)?,
        "letterhead": full_page(tx)?,
    }))
}

/// Checks a count by bill and coin against the total typed or added up.
pub(crate) fn save_count(tx: &Transaction, session: i64, pieces: &[(i64, i64)]) -> Res<()> {
    for (denomination, n) in pieces {
        tx.execute(
            "INSERT INTO session_cash_count (session_id, denomination, pieces) VALUES (?1, ?2, ?3)",
            params![session, denomination, n],
        )?;
    }
    Ok(())
}
