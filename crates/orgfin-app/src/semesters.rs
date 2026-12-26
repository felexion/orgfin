// SPDX-License-Identifier: GPL-3.0-or-later
//! Closing a semester, and looking at the ones that are closed.

use orgfin_db::postings;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::clearance;
use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, term_label, total,
    Res, Semester,
};
use crate::documents::{self, Issued};
use crate::enrollment::{self, FeeItem, FeePart};
use crate::expenses::list_expenses;
use crate::settings::{self, AcademicYear, Officer, SemesterInput};
use crate::store::Store;
use crate::text::{long_date, php};
use crate::turnover;

// ---------------------------------------------------------------------------
// Looking at a closed semester
// ---------------------------------------------------------------------------

/// Shows a closed semester in every list, or the current one again. While a
/// closed one is shown, the connection refuses every change.
pub fn view(conn: &Connection, semester: Option<i64>) -> Res<()> {
    conn.pragma_update(None, "query_only", false)?;
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS viewing (semester_id INTEGER NOT NULL);
         DELETE FROM temp.viewing;",
    )?;
    let Some(id) = semester else { return Ok(()) };
    let status: Option<String> = conn
        .query_row("SELECT status FROM semester WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    match status.as_deref() {
        Some("closed") => {
            conn.execute("INSERT INTO temp.viewing VALUES (?1)", [id])?;
            conn.pragma_update(None, "query_only", true)?;
            Ok(())
        }
        Some("open") => Ok(()),
        _ => Err(rule("That semester does not exist.")),
    }
}

/// The closed semester that is shown now.
pub fn viewed(conn: &Connection) -> Res<Option<i64>> {
    let any: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM temp.sqlite_master WHERE name = 'viewing')",
        [],
        |r| r.get(0),
    )?;
    if !any {
        return Ok(None);
    }
    Ok(conn
        .query_row("SELECT semester_id FROM temp.viewing", [], |r| r.get(0))
        .optional()?)
}

/// Lets `f` write what printing needs, such as the number of the paper, also
/// while a closed semester is shown.
pub fn printing<T>(conn: &mut Connection, f: impl FnOnce(&mut Connection) -> Res<T>) -> Res<T> {
    if viewed(conn)?.is_none() {
        return f(conn);
    }
    conn.pragma_update(None, "query_only", false)?;
    let done = f(conn);
    conn.pragma_update(None, "query_only", true)?;
    done
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counted {
    pub place: String,
    pub expected: i64,
    pub counted: i64,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Closing {
    pub date: String,
    pub by: String,
    /// What moved on to the next semester.
    pub carried: i64,
    pub counts: Vec<Counted>,
    /// The report, when it closed with a turnover to new officers.
    pub turnover: Option<Issued>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemesterRow {
    pub id: i64,
    pub label: String,
    pub starts_on: String,
    /// The day it closed, or the planned end if it is known.
    pub ends_on: Option<String>,
    pub closing: Option<Closing>,
}

/// Every semester in the books, newest first. The first is the current one.
pub fn list(conn: &Connection) -> Res<Vec<SemesterRow>> {
    let mut rows: Vec<SemesterRow> = conn
        .prepare(
            "SELECT s.id, s.term, y.label, s.starts_on, COALESCE(c.closed_on, s.ends_on),
                    c.closed_on, c.closed_by, c.carried, t.document_id, d.number
               FROM semester s JOIN academic_year y ON y.id = s.academic_year_id
               LEFT JOIN semester_closing c ON c.semester_id = s.id
               LEFT JOIN turnover t ON t.semester_id = s.id LEFT JOIN document d ON d.id = t.document_id
              WHERE s.status <> 'planned' ORDER BY s.starts_on DESC",
        )?
        .query_map([], |r| {
            let closed_on: Option<String> = r.get(5)?;
            Ok(SemesterRow {
                id: r.get(0)?,
                label: format!(
                    "{}, AY {}",
                    term_label(&r.get::<_, String>(1)?),
                    r.get::<_, String>(2)?
                ),
                starts_on: r.get(3)?,
                ends_on: r.get(4)?,
                closing: match closed_on {
                    Some(date) => Some(Closing {
                        date,
                        by: r.get(6)?,
                        carried: r.get(7)?,
                        counts: Vec::new(),
                        turnover: r
                            .get::<_, Option<i64>>(8)?
                            .map(|document_id| {
                                Ok::<_, rusqlite::Error>(Issued {
                                    document_id,
                                    number: r.get(9)?,
                                })
                            })
                            .transpose()?,
                    }),
                    None => None,
                },
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut counts = conn.prepare(
        "SELECT l.name, c.expected, c.counted, c.note
           FROM semester_cash_count c JOIN location l ON l.id = c.location_id
          WHERE c.semester_id = ?1 ORDER BY l.sort_order, l.id",
    )?;
    for row in &mut rows {
        if let Some(c) = &mut row.closing {
            c.counts = counts
                .query_map([row.id], |r| {
                    Ok(Counted {
                        place: r.get(0)?,
                        expected: r.get(1)?,
                        counted: r.get(2)?,
                        note: r.get(3)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
        }
    }
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Before closing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// `stop`: the semester can't close yet. `look`: worth a look first.
    /// `fine`: nothing to do.
    pub level: &'static str,
    pub title: String,
    pub details: Vec<String>,
    /// The page where it is settled, if there is one.
    pub page: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub location_id: i64,
    pub name: String,
    pub expected: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    pub fund: String,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preparation {
    pub checks: Vec<Check>,
    /// Places with cash to count.
    pub places: Vec<Place>,
    pub leftovers: Vec<Leftover>,
    /// The day of the last entry. Closing can't be dated before it.
    pub last_entry: Option<String>,
    pub next: NextSemester,
    /// Offered when the next semester starts a new academic year.
    pub following_year: AcademicYear,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextSemester {
    pub academic_year: AcademicYear,
    pub semester: SemesterInput,
    /// Sets the limit on promissory notes.
    pub expected_members: Option<i64>,
    /// By the funds of the semester that closes.
    pub fees: Vec<FeeItem>,
}

fn check(
    level: &'static str,
    page: impl Into<Option<&'static str>>,
    title: impl Into<String>,
    details: Vec<String>,
) -> Check {
    Check {
        level,
        title: title.into(),
        details,
        page: page.into(),
    }
}

fn many(n: usize, one: &str, more: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {more}")
    }
}

pub(crate) fn stage_label(stage: &str) -> &'static str {
    match stage {
        "proposed" => "proposed",
        "approved" => "approved, with no DV yet",
        "dv_issued" => "waiting for signatures",
        "dv_signed" => "signed, not released",
        "cash_withdrawn" => "cash withdrawn, not released",
        "released" => "released, receipts not complete",
        "receipts_in" => "waiting for its liquidation report",
        _ => "liquidation report not adopted yet",
    }
}

fn checks(conn: &Connection, sem: &Semester, today: &str) -> Res<Vec<Check>> {
    let mut out = Vec::new();

    let sessions: Vec<String> = enrollment::list_sessions(conn)?
        .into_iter()
        .filter(|s| s.state != "ended")
        .map(|s| format!("{}, {}", s.label, long_date(&s.date)))
        .collect();
    out.push(if sessions.is_empty() {
        check(
            "fine",
            "enrollment",
            "Every enrollment session has ended",
            vec![],
        )
    } else {
        check(
            "stop",
            "enrollment",
            "End the enrollment session first",
            sessions,
        )
    });

    let (mut waiting, mut unliquidated) = (Vec::new(), Vec::new());
    for x in list_expenses(conn)? {
        let line = format!(
            "{}, {}, {}: {}",
            x.project,
            x.payee,
            php(x.total),
            stage_label(&x.stage)
        );
        match x.stage.as_str() {
            "closed" | "cancelled" => {}
            // Reported with the expense it adds to.
            "released" | "receipts_in" | "liquidated" if x.kind == "supplemental" => {}
            "released" | "receipts_in" | "liquidated" => unliquidated.push(line),
            _ => waiting.push(line),
        }
    }
    out.push(if waiting.is_empty() {
        check(
            "fine",
            "expenses",
            "No expense is waiting for its cash",
            vec![],
        )
    } else {
        check(
            "stop",
            "expenses",
            "Release or cancel the open expenses",
            waiting,
        )
    });
    out.push(if unliquidated.is_empty() {
        check("fine", "liquidation", "Every release is liquidated", vec![])
    } else {
        check(
            "stop",
            "liquidation",
            "Liquidate what was released",
            unliquidated,
        )
    });

    let cash: i64 = conn.query_row(
        "SELECT COALESCE(SUM(balance), 0) FROM location_balance WHERE kind = 'cash_on_hand'",
        [],
        |r| r.get(0),
    )?;
    out.push(if cash > 0 {
        check(
            "look",
            "journal",
            format!("{} is not in the bank", php(cash)),
            vec![
                "Deposit it before closing, or it stays in Cash on Hand next semester.".to_owned(),
            ],
        )
    } else {
        check("fine", "journal", "All collections are deposited", vec![])
    });

    let petty = crate::petty::state(conn)?;
    if petty.balance > 0 {
        out.push(check(
            "look",
            "petty",
            format!("{} is in Petty Cash", php(petty.balance)),
            vec!["Give it back to the bank, or it stays there. Next semester needs a new resolution to spend it.".to_owned()],
        ));
    }

    let unchecked: Vec<String> = crate::checks::checks(conn)?
        .places
        .into_iter()
        .filter(|p| p.kind == "bank" && p.balance != 0 && p.checked.is_none())
        .map(|p| format!("{}, {} in the books", p.name, php(p.balance)))
        .collect();
    if !unchecked.is_empty() {
        out.push(check(
            "look",
            "counts",
            "Compare the bank with its passbook",
            unchecked,
        ));
    }

    let budgeted: i64 = conn.query_row(
        "SELECT COALESCE(SUM(allocated_remaining), 0) FROM fund_allocation WHERE semester_id = ?1",
        [sem.id],
        |r| r.get(0),
    )?;
    if budgeted > 0 {
        out.push(check(
            "look",
            "resolutions",
            format!("{} is budgeted and not spent", php(budgeted)),
            vec![
                "Budgets end with the semester. The money moves on with the other leftovers."
                    .to_owned(),
            ],
        ));
    }

    let debts = clearance::debts(conn)?;
    let of = |kind: &str| -> (usize, i64) {
        let list: Vec<i64> = debts
            .values()
            .flatten()
            .filter(|d| d.kind == kind)
            .map(|d| d.amount)
            .collect();
        (list.len(), list.iter().sum())
    };
    let owed: Vec<String> = [
        (
            "fee",
            "fee balance without a note",
            "fee balances without a note",
        ),
        ("note", "promissory note", "promissory notes"),
        ("fine", "fine", "fines"),
    ]
    .into_iter()
    .filter_map(|(kind, one, more)| {
        let (n, amount) = of(kind);
        (n > 0).then(|| format!("{}, {}", many(n, one, more), php(amount)))
    })
    .collect();
    out.push(if owed.is_empty() {
        check("fine", "clearance", "No member owes anything", vec![])
    } else {
        let mut details = owed;
        details
            .push("These stay with the members. They can be collected next semester.".to_owned());
        check("look", "clearance", "Members still owe", details)
    });

    let ends: Option<String> = conn.query_row(
        "SELECT ends_on FROM semester WHERE id = ?1",
        [sem.id],
        |r| r.get(0),
    )?;
    if let Some(ends) = ends.filter(|e| today < e.as_str()) {
        out.push(check(
            "look",
            None,
            format!("The semester was planned to end on {}", long_date(&ends)),
            vec!["Nothing more can be recorded in it once it is closed.".to_owned()],
        ));
    }
    Ok(out)
}

fn places(conn: &Connection) -> Res<Vec<Place>> {
    Ok(conn
        .prepare(
            "SELECT l.id, l.name, b.balance FROM location l JOIN location_balance b ON b.location_id = l.id
              WHERE l.kind <> 'bank' AND (l.active = 1 OR b.balance <> 0) ORDER BY l.sort_order, l.id",
        )?
        .query_map([], |r| {
            Ok(Place {
                location_id: r.get(0)?,
                name: r.get(1)?,
                expected: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?)
}

fn last_entry(conn: &Connection, sem: i64) -> Res<Option<String>> {
    Ok(conn.query_row(
        "SELECT MAX(entry_date) FROM journal_entry WHERE semester_id = ?1",
        [sem],
        |r| r.get(0),
    )?)
}

/// The checklist, what there is to count and to carry over, and a start for
/// the next semester.
pub fn prepare(conn: &Connection, today: &str) -> Res<Preparation> {
    parse_date("The date", today)?;
    let sem = current(conn)?;
    let leftovers = conn
        .prepare(
            "SELECT b.name, b.balance FROM fund_balance b JOIN fund f ON f.id = b.fund_id
              WHERE b.semester_id = ?1 AND b.balance <> 0 ORDER BY f.sort_order, f.id",
        )?
        .query_map([sem.id], |r| {
            Ok(Leftover {
                fund: r.get(0)?,
                amount: r.get(1)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let s = settings::settings(conn)?;
    let enrolled: i64 = conn.query_row(
        "SELECT COUNT(*) FROM enrollment_balance WHERE semester_id = ?1 AND paid > 0",
        [sem.id],
        |r| r.get(0),
    )?;
    let following_year = following_year(&s.academic_year);
    let (academic_year, term) = if s.semester.term == "1" {
        (s.academic_year, "2")
    } else {
        (following_year.clone(), "1")
    };
    Ok(Preparation {
        checks: checks(conn, &sem, today)?,
        places: places(conn)?,
        leftovers,
        last_entry: last_entry(conn, sem.id)?,
        next: NextSemester {
            academic_year,
            semester: SemesterInput {
                term: term.to_owned(),
                starts_on: String::new(),
                ends_on: None,
                enrollment_ends_on: None,
            },
            expected_members: (enrolled > 0).then_some(enrolled),
            fees: enrollment::fee_schedule(conn)?.items,
        },
        following_year,
    })
}

/// The same days, one year later.
fn following_year(y: &AcademicYear) -> AcademicYear {
    let later = |date: &str| match (
        date.get(..4).and_then(|y| y.parse::<i32>().ok()),
        date.get(4..),
    ) {
        (Some(year), Some("-02-29")) => format!("{}-02-28", year + 1),
        (Some(year), Some(rest)) => format!("{}{rest}", year + 1),
        _ => String::new(),
    };
    let label = match y
        .label
        .split_once('-')
        .and_then(|(_, b)| b.parse::<i32>().ok())
    {
        Some(b) => format!("{b}-{}", b + 1),
        None => String::new(),
    };
    AcademicYear {
        label,
        starts_on: later(&y.starts_on),
        ends_on: y.ends_on.as_deref().map(later),
    }
}

// ---------------------------------------------------------------------------
// Closing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Count {
    pub location_id: i64,
    pub counted: i64,
    /// Why it differs from the books.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseInput {
    pub date: String,
    pub by: String,
    pub counts: Vec<Count>,
    pub next: NextSemester,
    /// The new officers, when others take over with the new academic year.
    #[serde(default)]
    pub turnover: Option<Vec<Officer>>,
}

/// The semester that is open, and never one that is only shown.
fn current(conn: &Connection) -> Res<Semester> {
    if viewed(conn)?.is_some() {
        return Err(rule("Go back to the current semester first."));
    }
    open_semester(conn)
}

/// Closes the open semester and opens the next one. Everything is tried
/// first, so that nothing is wrong when `backup` runs, and the books change
/// only after it succeeds.
pub fn close(
    conn: &mut Connection,
    store: &Store,
    input: &CloseInput,
    backup: impl FnOnce(&Connection) -> Res<()>,
) -> Res<()> {
    let trial = conn.transaction()?;
    run(&trial, store, input)?;
    trial.rollback()?;
    backup(conn)?;
    let tx = conn.transaction()?;
    run(&tx, store, input)?;
    tx.commit()?;
    Ok(())
}

fn run(tx: &Transaction, store: &Store, input: &CloseInput) -> Res<()> {
    let sem = current(tx)?;
    let by = required("Who closes the semester", &input.by)?;
    parse_date("The closing date", &input.date)?;
    if let Some(last) = last_entry(tx, sem.id)? {
        check_order("The last entry", &last, "The closing date", &input.date)?;
    }
    if let Some(c) = checks(tx, &sem, &input.date)?
        .into_iter()
        .find(|c| c.level == "stop")
    {
        return Err(rule(format!("{}: {}.", c.title, c.details.join("; "))));
    }
    save_counts(tx, sem.id, &input.counts)?;
    // Printed while the outgoing officers are still the ones in office.
    let report = match &input.turnover {
        Some(officers) => {
            if input.next.academic_year.label.trim() == sem.ay_label {
                return Err(rule("New officers take over with a new academic year."));
            }
            turnover::check_officers(officers)?;
            Some(documents::issue(
                tx,
                store,
                "TR",
                &sem,
                &input.date,
                None,
                |number| turnover::paper(tx, &sem, officers, number, &input.date),
            )?)
        }
        None => None,
    };
    let next = open_next(tx, &sem, &input.next, input.turnover.as_deref())?;
    let carried: i64 = total(
        tx.prepare("SELECT balance FROM fund_balance WHERE semester_id = ?1")?
            .query_map([sem.id], |r| r.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?,
    )?;
    let roll = if report.is_some() {
        postings::turnover
    } else {
        postings::close_semester
    };
    let entry = roll(tx, sem.id, next, &input.date, &now())?;
    tx.execute(
        "INSERT INTO semester_closing (semester_id, closed_on, closed_by, carried, entry_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![sem.id, input.date, by, carried, entry],
    )?;
    if let Some(r) = report {
        tx.execute(
            "INSERT INTO turnover (semester_id, document_id) VALUES (?1, ?2)",
            [sem.id, r.document_id],
        )?;
    }
    let mut after = serde_json::to_value(input)?;
    after["carried"] = json!(carried);
    after["nextSemesterId"] = json!(next);
    audit(
        tx,
        "close_semester",
        "semester",
        Some(sem.id),
        None,
        Some(after),
    )
}

fn save_counts(tx: &Transaction, sem: i64, counts: &[Count]) -> Res<()> {
    for p in places(tx)? {
        let c = counts
            .iter()
            .find(|c| c.location_id == p.location_id)
            .ok_or_else(|| rule(format!("Count the cash in {}.", p.name)))?;
        if c.counted < 0 {
            return Err(rule("The counted cash can't be negative."));
        }
        let note = clean(&c.note).filter(|_| c.counted != p.expected);
        if c.counted != p.expected && note.is_none() {
            return Err(rule(format!(
                "{} holds {} in the books and {} was counted. Say why they differ.",
                p.name,
                php(p.expected),
                php(c.counted)
            )));
        }
        tx.execute(
            "INSERT INTO semester_cash_count (semester_id, location_id, expected, counted, note)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![sem, p.location_id, p.expected, c.counted, note],
        )?;
    }
    Ok(())
}

/// Creates the next semester with the same funds, its fees and, for a new
/// academic year, the same officers or the ones who take over.
fn open_next(
    tx: &Transaction,
    sem: &Semester,
    n: &NextSemester,
    officers: Option<&[Officer]>,
) -> Res<i64> {
    let (term, starts_on): (String, String) = tx.query_row(
        "SELECT term, starts_on FROM semester WHERE id = ?1",
        [sem.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let s = &n.semester;
    let (end, enrollment_ends) = settings::check_semester(s)?;
    if s.starts_on <= starts_on {
        return Err(rule(format!(
            "The next semester has to start after this one did ({}).",
            long_date(&starts_on)
        )));
    }
    if n.expected_members
        .is_some_and(|m| !(1..=100_000).contains(&m))
    {
        return Err(rule("Enter how many members you expect, at least 1."));
    }
    let y = &n.academic_year;
    let label = y.label.trim();
    let year = if label == sem.ay_label {
        // Their codes sort in the order of the school year.
        if s.term <= term {
            return Err(rule(format!(
                "The {} of AY {label} is already in the books or has passed. Choose a later term, or the next academic year.",
                term_label(&s.term)
            )));
        }
        sem.ay_id
    } else {
        let (code, year_end) = settings::check_year(y)?;
        if label <= sem.ay_label.as_str() {
            return Err(rule(format!(
                "The next academic year comes after {}.",
                sem.ay_label
            )));
        }
        tx.execute(
            "INSERT INTO academic_year (code, label, starts_on, ends_on) VALUES (?1, ?2, ?3, ?4)",
            params![code, label, y.starts_on, year_end],
        )?;
        let id = tx.last_insert_rowid();
        match officers {
            Some(new) => settings::write_officers(tx, id, new)?,
            None => {
                tx.execute(
                    "INSERT INTO officer (academic_year_id, role_key, full_name, printed_title)
                     SELECT ?1, role_key, full_name, printed_title FROM officer WHERE academic_year_id = ?2",
                    [id, sem.ay_id],
                )?;
            }
        }
        id
    };
    tx.execute(
        "INSERT INTO semester (academic_year_id, term, starts_on, ends_on, enrollment_ends_on, expected_members,
                               pn_cap_bp, pn_min_payment_bp, pn_term_months, pn_policy_ref)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, pn_cap_bp, pn_min_payment_bp, pn_term_months, pn_policy_ref
           FROM semester WHERE id = ?7",
        params![
            year,
            s.term,
            s.starts_on,
            end,
            enrollment_ends,
            n.expected_members,
            sem.id
        ],
    )?;
    let next = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO fund (semester_id, template_id, code, name, role, restricted, sort_order)
         SELECT ?1, template_id, code, name, role, restricted, sort_order
           FROM fund WHERE semester_id = ?2 ORDER BY sort_order, id",
        [next, sem.id],
    )?;
    settings::ensure_fund(tx, next, "previous_semester")?;
    if officers.is_some() {
        settings::ensure_fund(tx, next, "previous_administration")?;
        // Only a resolution spends what the last administration left.
        tx.execute(
            "UPDATE fund SET restricted = 1 WHERE semester_id = ?1 AND role = 'previous_administration'",
            [next],
        )?;
    }
    if !n.fees.is_empty() {
        let fees = n
            .fees
            .iter()
            .map(|f| move_fee(tx, f, sem.id, next))
            .collect::<Res<Vec<_>>>()?;
        enrollment::write_fees(tx, next, &fees)?;
    }
    Ok(next)
}

/// The fee with each part in the next semester's fund of the same code.
fn move_fee(tx: &Transaction, f: &FeeItem, from: i64, to: i64) -> Res<FeeItem> {
    let parts = f
        .parts
        .iter()
        .map(|p| {
            let fund_id = tx
                .query_row(
                    "SELECT n.id FROM fund o JOIN fund n ON n.code = o.code AND n.semester_id = ?3
                      WHERE o.id = ?1 AND o.semester_id = ?2",
                    params![p.fund_id, from, to],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| rule(format!("Choose the funds that {} goes to.", f.name)))?;
            Ok(FeePart {
                fund_id,
                amount: p.amount,
            })
        })
        .collect::<Res<_>>()?;
    Ok(FeeItem {
        id: None,
        name: f.name.clone(),
        optional: f.optional,
        parts,
    })
}
