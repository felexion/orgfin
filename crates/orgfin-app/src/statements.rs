// SPDX-License-Identifier: GPL-3.0-or-later
//! Statements for any days: the Statement of Cash Flows and the movement of
//! each fund. Both come straight from the journal, so they always agree with
//! the books, and each note lists the entries behind its row.

use std::collections::BTreeMap;

use chrono::{Days, Months, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::checks::{standing, Standing, UP_TO};
use crate::common::{
    audit, check_order, open_semester, parse_date, rule, semester_label, Res, Semester,
};
use crate::documents::{self, signatory, InCharge, Issued};
use crate::enrollment::day_label;
use crate::notes::full_page;
use crate::store::Store;
use crate::text::{long_date, php};

/// One line of a note.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub date: String,
    pub reference: Option<String>,
    pub particulars: String,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub name: String,
    /// The number of the note that lists its entries.
    pub note: usize,
    pub amount: i64,
    pub items: Vec<Item>,
}

/// A place where money is kept, at the start and the end.
#[derive(Debug, Clone, Serialize)]
pub struct Place {
    pub name: String,
    pub kind: String,
    pub beginning: i64,
    pub ending: i64,
    /// `None` when nobody checked it since its last entry.
    pub checked: Option<Standing>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CashFlow {
    pub places: Vec<Place>,
    pub beginning: i64,
    pub receipts: Vec<Row>,
    pub received: i64,
    /// One for each project, less the cash returned.
    pub projects: Vec<Row>,
    /// Withholding tax, bank charges and petty cash.
    pub others: Vec<Row>,
    pub paid: i64,
    pub ending: i64,
    /// What was really there, once every place is checked.
    pub actual: Option<i64>,
    /// Cash over when above zero, short when below.
    pub difference: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundMovement {
    pub name: String,
    pub restricted: bool,
    pub opening: i64,
    pub received: i64,
    pub spent: i64,
    pub transferred: i64,
    pub closing: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Statement {
    pub from: String,
    pub to: String,
    pub cash: CashFlow,
    pub funds: Vec<FundMovement>,
}

/// Sorts rows as the statement prints them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    /// By the category's place in the list.
    Income(i64, String),
    Interest,
    Project(i64, String),
    Tax,
    Charge,
    PettyCash,
}

fn check_period(from: &str, to: &str) -> Res<()> {
    parse_date("The first day", from)?;
    check_order("The first day", from, "The last day", to)
}

/// Both statements, from one day to another, both included.
pub fn statement(conn: &Connection, from: &str, to: &str) -> Res<Statement> {
    check_period(from, to)?;
    let sem = open_semester(conn)?;
    Ok(Statement {
        from: from.to_owned(),
        to: to.to_owned(),
        cash: cash_flow(conn, &sem, from, to)?,
        funds: movements(conn, &sem, from, to)?,
    })
}

fn cash_flow(conn: &Connection, sem: &Semester, from: &str, to: &str) -> Res<CashFlow> {
    // Money that was already there when the books began is part of the
    // beginning, whatever day it was typed for.
    let places = conn
        .prepare(&format!(
            "SELECT p.id, p.name, p.kind,
                    COALESCE(SUM(l.amount) FILTER (
                        WHERE e.entry_date < ?2 OR COALESCE(o.kind, e.kind) = 'opening_balance'), 0),
                    COALESCE(SUM(l.amount), 0)
               FROM location p
               LEFT JOIN (journal_line l JOIN journal_entry e ON e.id = l.entry_id AND e.entry_date <= ?3 AND {UP_TO}
                          LEFT JOIN journal_entry o ON o.id = e.reverses_entry_id) ON l.location_id = p.id
              GROUP BY p.id
              ORDER BY CASE p.kind WHEN 'bank' THEN 1 WHEN 'cash_on_hand' THEN 2 ELSE 3 END, p.sort_order, p.id"
        ))?
        .query_map(params![sem.id, from, to], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                Place {
                    name: r.get(1)?,
                    kind: r.get(2)?,
                    beginning: r.get(3)?,
                    ending: r.get(4)?,
                    checked: None,
                },
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|(id, mut p)| {
            p.checked = standing(conn, sem.id, id, from, to)?;
            Ok(p)
        })
        .collect::<Res<Vec<Place>>>()?;
    let mut groups = groups(conn, sem, from, to)?;
    let mut note = 0;
    let mut take = |wanted: fn(&Group) -> bool, sign: i64| -> Vec<Row> {
        let mut rows = Vec::new();
        groups.retain(|group, items| {
            if !wanted(group) {
                return true;
            }
            note += 1;
            for i in items.iter_mut() {
                i.amount *= sign;
            }
            rows.push(Row {
                name: match group {
                    Group::Income(_, name) | Group::Project(_, name) => name.clone(),
                    Group::Interest => "Interest earned on bank deposits".into(),
                    Group::Tax => "Withholding tax".into(),
                    Group::Charge => "Bank charges".into(),
                    Group::PettyCash => "Petty cash".into(),
                },
                note,
                amount: items.iter().map(|i| i.amount).sum(),
                items: std::mem::take(items),
            });
            false
        });
        rows
    };
    let receipts = take(|g| matches!(g, Group::Income(..) | Group::Interest), 1);
    let projects = take(|g| matches!(g, Group::Project(..)), -1);
    let others = take(|_| true, -1);
    let sum = |rows: &[Row]| rows.iter().map(|r| r.amount).sum::<i64>();
    let ending = places.iter().map(|p| p.ending).sum();
    // An empty place that nobody checked says nothing.
    let complete = places.iter().all(|p| p.ending == 0 || p.checked.is_some());
    let difference = complete.then(|| {
        places
            .iter()
            .filter_map(|p| p.checked.as_ref())
            .map(Standing::difference)
            .sum::<i64>()
    });
    Ok(CashFlow {
        beginning: places.iter().map(|p| p.beginning).sum(),
        received: sum(&receipts),
        paid: sum(&projects) + sum(&others),
        actual: difference.map(|d| ending + d),
        ending,
        difference,
        places,
        receipts,
        projects,
        others,
    })
}

struct Entry {
    id: i64,
    date: String,
    kind: String,
    amount: i64,
    reverses: Option<i64>,
    category: Option<(i64, String, String)>,
    bank: Option<String>,
    project: Option<(i64, String)>,
    payee: Option<String>,
    purpose: Option<String>,
    paper: Option<String>,
    reference: Option<String>,
    /// The enrollment session it was collected in.
    session: Option<(i64, i64)>,
    receipt: Option<String>,
    payer: Option<String>,
}

/// What members paid on one day.
#[derive(Default)]
struct Day {
    /// Of the enrollment session.
    number: i64,
    receipts: Vec<String>,
    amount: i64,
}

/// The entries that changed the total cash, under the row each belongs to.
fn groups(
    conn: &Connection,
    sem: &Semester,
    from: &str,
    to: &str,
) -> Res<BTreeMap<Group, Vec<Item>>> {
    // An entry that undoes another one is described by the one it undoes.
    let entries: Vec<Entry> = conn
        .prepare(&format!(
            "SELECT e.id, e.entry_date, b.kind, e.reverses_entry_id,
                    (SELECT COALESCE(SUM(l.amount), 0) FROM journal_line l
                      WHERE l.entry_id = e.id AND l.location_id IS NOT NULL) AS moved,
                    k.sort_order, k.name, k.kind, a.type, p.id, p.name,
                    COALESCE(x.payee_name, v.payee_name), COALESCE(x.purpose, v.purpose),
                    CASE b.kind WHEN 'cash_return' THEN rd.number WHEN 'petty_cash_spend' THEN vd.number ELSE xd.number END,
                    b.reference, s.id, COALESCE(s.day, 0), c.receipt_no, c.payer_name
               FROM journal_entry e
               JOIN journal_entry b ON b.id = COALESCE(e.reverses_entry_id, e.id)
               LEFT JOIN income_category k ON k.id = b.income_category_id
               LEFT JOIN bank_adjustment a ON a.entry_id = b.id
               LEFT JOIN journal_entry_project j ON j.entry_id = b.id
               LEFT JOIN project p ON p.id = j.project_id
               LEFT JOIN expense x ON x.id = b.expense_id
               LEFT JOIN document xd ON xd.id = x.dv_document_id
               LEFT JOIN document rd ON rd.id = x.crr_document_id
               LEFT JOIN petty_cash_voucher v ON v.entry_id = b.id
               LEFT JOIN document vd ON vd.id = v.document_id
               LEFT JOIN collection_receipt c ON c.entry_id = b.id
               LEFT JOIN enrollment_session s ON s.id = c.session_id
              WHERE {UP_TO} AND e.entry_date BETWEEN ?2 AND ?3 AND b.kind <> 'opening_balance'
              ORDER BY e.entry_date, e.id"
        ))?
        .query_map(params![sem.id, from, to], |r| {
            Ok(Entry {
                id: r.get(0)?,
                date: r.get(1)?,
                kind: r.get(2)?,
                reverses: r.get(3)?,
                amount: r.get(4)?,
                category: r
                    .get::<_, Option<i64>>(5)?
                    .map(|order| Ok::<_, rusqlite::Error>((order, r.get(6)?, r.get(7)?)))
                    .transpose()?,
                bank: r.get(8)?,
                project: r
                    .get::<_, Option<i64>>(9)?
                    .map(|id| Ok::<_, rusqlite::Error>((id, r.get(10)?)))
                    .transpose()?,
                payee: r.get(11)?,
                purpose: r.get(12)?,
                paper: r.get(13)?,
                reference: r.get(14)?,
                session: r
                    .get::<_, Option<i64>>(15)?
                    .map(|id| Ok::<_, rusqlite::Error>((id, r.get(16)?)))
                    .transpose()?,
                receipt: r.get(17)?,
                payer: r.get(18)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    // An entry and the one that undid it, both in these days, are left out.
    let mut undone: Vec<i64> = Vec::new();
    for e in &entries {
        if let Some(o) = e.reverses {
            if entries.iter().any(|x| x.id == o) {
                undone.extend([e.id, o]);
            }
        }
    }
    undone.sort_unstable();
    let mut out: BTreeMap<Group, Vec<Item>> = BTreeMap::new();
    // Receipts of members are listed by day, not one by one.
    let mut days: BTreeMap<(Group, String, Option<i64>), Day> = BTreeMap::new();
    for e in entries {
        if e.amount == 0 || undone.binary_search(&e.id).is_ok() {
            continue;
        }
        let group = match (e.kind.as_str(), &e.category, &e.project) {
            ("income", Some((order, name, _)), _) => Group::Income(*order, name.clone()),
            ("bank_adjustment", ..) => match e.bank.as_deref() {
                Some("interest") => Group::Interest,
                Some("tax") => Group::Tax,
                Some(_) => Group::Charge,
                None if (e.amount > 0) == e.reverses.is_none() => Group::Interest,
                None => Group::Charge,
            },
            ("petty_cash_spend", ..) => Group::PettyCash,
            (_, _, Some((id, name))) => Group::Project(*id, name.clone()),
            _ => {
                return Err(crate::common::internal(format!(
                    "journal entry {} has no row in the statement",
                    e.id
                )))
            }
        };
        let from_member = e
            .category
            .as_ref()
            .is_some_and(|(_, _, kind)| kind != "other" && kind != "manual");
        if from_member && e.reverses.is_none() {
            let day = days
                .entry((group, e.date, e.session.map(|s| s.0)))
                .or_default();
            day.number = e.session.map_or(0, |s| s.1);
            day.receipts.extend(e.receipt);
            day.amount += e.amount;
            continue;
        }
        let about = match e.kind.as_str() {
            "income" => e.payer.unwrap_or_else(|| "Income".into()),
            "bank_adjustment" => "Bank passbook".into(),
            "cash_return" => format!("Cash returned by {}", e.payee.unwrap_or_default()),
            _ => match (e.payee, e.purpose) {
                (Some(payee), Some(purpose)) => format!("{payee}: {purpose}"),
                _ => "Payment".into(),
            },
        };
        out.entry(group).or_default().push(Item {
            date: e.date,
            reference: e.paper.or(e.receipt).or(e.reference),
            particulars: if e.reverses.is_some() {
                format!("Undone: {about}")
            } else {
                about
            },
            amount: e.amount,
        });
    }
    for ((group, date, session), day) in days {
        let mut numbers = day.receipts;
        let count = numbers.len();
        numbers.sort_by_key(|n| (n.len(), n.clone()));
        let what = if session.is_some() {
            day_label(day.number)
        } else {
            "Outside enrollment"
        };
        out.entry(group).or_default().push(Item {
            date,
            reference: match (numbers.first(), numbers.last()) {
                (Some(a), Some(b)) if a != b => Some(format!("{a} to {b}")),
                (a, _) => a.cloned(),
            },
            particulars: format!(
                "{what}, {count} receipt{}",
                if count == 1 { "" } else { "s" }
            ),
            amount: day.amount,
        });
    }
    for items in out.values_mut() {
        items.sort_by(|a, b| a.date.cmp(&b.date));
    }
    Ok(out)
}

/// Every fund of the semester. What an earlier semester left is part of the
/// opening balance, and what the next one took over is not shown.
fn movements(conn: &Connection, sem: &Semester, from: &str, to: &str) -> Res<Vec<FundMovement>> {
    Ok(conn
        .prepare(
            "WITH line AS (
                 SELECT l.fund_id, l.amount, COALESCE(o.kind, e.kind) AS kind,
                        -- Interest, also when it is undone. Charges and tax are not.
                        COALESCE(o.kind, e.kind) = 'bank_adjustment'
                            AND (l.amount > 0) = (o.id IS NULL) AS interest,
                        e.semester_id <> ?1 OR e.entry_date < ?2
                            OR COALESCE(o.kind, e.kind) = 'opening_balance' AS before
                   FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
                   LEFT JOIN journal_entry o ON o.id = e.reverses_entry_id
                  WHERE (e.semester_id <> ?1 OR e.entry_date <= ?3)
                    AND NOT (e.semester_id = ?1 AND e.kind IN ('semester_close', 'turnover')))
             SELECT f.name, f.restricted,
                    COALESCE(SUM(l.amount) FILTER (WHERE l.before), 0),
                    COALESCE(SUM(l.amount) FILTER (WHERE NOT l.before AND (l.kind = 'income'
                        OR l.interest)), 0),
                    -COALESCE(SUM(l.amount) FILTER (WHERE NOT l.before
                        AND l.kind NOT IN ('income', 'fund_transfer')
                        AND NOT l.interest), 0),
                    COALESCE(SUM(l.amount) FILTER (WHERE NOT l.before AND l.kind = 'fund_transfer'), 0),
                    COALESCE(SUM(l.amount), 0)
               FROM fund f LEFT JOIN line l ON l.fund_id = f.id
              WHERE f.semester_id = ?1 GROUP BY f.id ORDER BY f.sort_order, f.id",
        )?
        .query_map(params![sem.id, from, to], |r| {
            Ok(FundMovement {
                name: r.get(0)?,
                restricted: r.get(1)?,
                opening: r.get(2)?,
                received: r.get(3)?,
                spent: r.get(4)?,
                transferred: r.get(5)?,
                closing: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?)
}

// ---------------------------------------------------------------------------
// The days to choose from, and the statements on record
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Period {
    pub label: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub document_id: i64,
    /// `SCF`, `FM`, or `MR` for the report to a meeting.
    pub kind: String,
    /// The meeting a report was for.
    pub meeting: Option<String>,
    pub number: String,
    pub date: String,
    pub from: String,
    pub to: String,
    pub voided: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Statements {
    /// The semester first, then its quarters.
    pub periods: Vec<Period>,
    /// Newest first.
    pub issued: Vec<Issue>,
}

pub fn statements(conn: &Connection, today: &str) -> Res<Statements> {
    parse_date("Today", today)?;
    let sem = open_semester(conn)?;
    // Entries can be dated outside the semester's own days.
    let (from, to, ay_from, ay_to): (String, String, String, Option<String>) = conn.query_row(
        "SELECT MIN(s.starts_on, COALESCE((SELECT MIN(entry_date) FROM journal_entry WHERE semester_id = s.id), s.starts_on)),
                CASE WHEN s.status = 'closed' THEN MAX(COALESCE(c.closed_on, s.ends_on, s.starts_on),
                          COALESCE((SELECT MAX(entry_date) FROM journal_entry WHERE semester_id = s.id), s.starts_on))
                     ELSE MAX(?2, s.starts_on) END,
                y.starts_on, y.ends_on
           FROM semester s JOIN academic_year y ON y.id = s.academic_year_id
           LEFT JOIN semester_closing c ON c.semester_id = s.id WHERE s.id = ?1",
        params![sem.id, today],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let mut periods = quarters(&from, &to, &ay_from, ay_to.as_deref())?;
    periods.insert(
        0,
        Period {
            label: "The semester".into(),
            from,
            to,
        },
    );
    let issued = conn
        .prepare(
            "SELECT d.id, d.doc_type, d.number, d.issued_on, p.from_on, p.to_on, d.status = 'void', p.meeting
               FROM period_statement p JOIN document d ON d.id = p.document_id
              WHERE p.semester_id = ?1 ORDER BY d.id DESC",
        )?
        .query_map([sem.id], |r| {
            Ok(Issue {
                document_id: r.get(0)?,
                kind: r.get(1)?,
                number: r.get(2)?,
                date: r.get(3)?,
                from: r.get(4)?,
                to: r.get(5)?,
                voided: r.get(6)?,
                meeting: r.get(7)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Statements { periods, issued })
}

/// Three months at a time from the start of the academic year. Only those
/// that share a day with `from` to `to`.
fn quarters(from: &str, to: &str, ay_from: &str, ay_to: Option<&str>) -> Res<Vec<Period>> {
    let start = parse_date("The academic year", ay_from)?;
    let end = match ay_to {
        Some(day) => parse_date("The academic year", day)?,
        None => NaiveDate::MAX,
    };
    let day = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
    let mut out = Vec::new();
    for n in 0..4u32 {
        let (Some(first), Some(next)) = (
            start.checked_add_months(Months::new(n * 3)),
            start.checked_add_months(Months::new(n * 3 + 3)),
        ) else {
            break;
        };
        let last = (next - Days::new(1)).min(end);
        let (first, last) = (day(first), day(last));
        if first > last || first.as_str() > to || last.as_str() < from {
            continue;
        }
        out.push(Period {
            label: format!("Quarter {}", n + 1),
            to: last.min(to.to_owned()),
            from: first,
        });
    }
    Ok(out)
}

/// Issues one of the two. The same days again void the earlier paper.
pub fn issue(
    conn: &mut Connection,
    store: &Store,
    kind: &str,
    (from, to): (&str, &str),
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    if kind != "SCF" && kind != "FM" {
        return Err(rule("There is no such statement."));
    }
    issue_with(
        conn,
        store,
        (kind, None),
        (from, to),
        date,
        in_charge,
        |_, s| {
            Ok(if kind == "SCF" {
                cash_data(&s.cash)
            } else {
                fund_data(&s.funds)
            })
        },
    )
}

/// Issues a paper about a period. `fill` gives what only this kind prints.
pub(crate) fn issue_with(
    conn: &mut Connection,
    store: &Store,
    (kind, meeting): (&str, Option<&str>),
    (from, to): (&str, &str),
    date: &str,
    in_charge: &InCharge,
    fill: impl FnOnce(&Connection, &Statement) -> Res<Value>,
) -> Res<Issued> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let s = statement(&tx, from, to)?;
    check_order("The last day of the statement", to, "The date", date)?;
    let old: Option<i64> = tx
        .query_row(
            "SELECT d.id FROM period_statement p JOIN document d ON d.id = p.document_id
              WHERE p.semester_id = ?1 AND d.doc_type = ?2 AND p.from_on = ?3 AND p.to_on = ?4
                AND p.meeting IS ?5 AND d.status <> 'void'",
            params![sem.id, kind, from, to, meeting],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(old) = old {
        documents::void(&tx, old, date, "Replaced by a newer statement")?;
    }
    let doc = documents::issue(&tx, store, kind, &sem, date, old, |number| {
        let mut data = fill(&tx, &s)?;
        data["number"] = json!(number);
        data["date"] = json!(long_date(date));
        data["semester"] = json!(semester_label(&tx, &sem)?);
        data["from"] = json!(long_date(from));
        data["to"] = json!(long_date(to));
        data["signatories"] = json!({
            "prepared": signatory(&tx, "treasurer", &in_charge.treasurer)?,
            "certified": signatory(&tx, "auditor", &in_charge.auditor)?,
            "approved": signatory(&tx, "president", &in_charge.president)?,
            "noted": signatory(&tx, "adviser", &in_charge.adviser)?,
        });
        data["letterhead"] = full_page(&tx)?;
        Ok(data)
    })?;
    tx.execute(
        "INSERT INTO period_statement (document_id, semester_id, from_on, to_on, meeting) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![doc.document_id, sem.id, from, to, meeting],
    )?;
    audit(
        &tx,
        "issue_statement",
        "document",
        Some(doc.document_id),
        None,
        Some(json!({ "number": doc.number, "from": from, "to": to })),
    )?;
    tx.commit()?;
    Ok(doc)
}

/// Amounts taken away print in parentheses, as accountants write them.
pub(crate) fn signed(amount: i64) -> String {
    if amount < 0 {
        format!("({})", php(-amount))
    } else {
        php(amount)
    }
}

pub(crate) fn cash_data(c: &CashFlow) -> Value {
    let rows = |rows: &[Row]| -> Vec<Value> {
        rows.iter()
            .map(|r| {
                json!({
                    "name": r.name,
                    "note": r.note,
                    "amount": signed(r.amount),
                    "items": r.items.iter().map(|i| json!({
                        "date": long_date(&i.date),
                        "reference": i.reference,
                        "particulars": i.particulars,
                        "amount": signed(i.amount),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect()
    };
    json!({
        "places": c.places.iter().map(|p| json!({
            "name": p.name,
            "kind": p.kind,
            "beginning": signed(p.beginning),
            "ending": signed(p.ending),
            // A place that never held anything takes no line.
            "used": p.beginning != 0 || p.ending != 0,
            "checked": p.checked.as_ref().map(|k| json!({
                "date": long_date(&k.date),
                "found": php(k.found),
                "pending": (k.pending != 0).then(|| signed(k.pending)),
                "note": k.note,
            })),
        })).collect::<Vec<_>>(),
        "beginning": signed(c.beginning),
        "receipts": rows(&c.receipts),
        "received": signed(c.received),
        "projects": rows(&c.projects),
        "others": rows(&c.others),
        "paid": signed(c.paid),
        "ending": signed(c.ending),
        "actual": c.actual.map(signed),
        "difference": c.difference.map(|d| php(d.abs())),
        "result": c.difference.map(|d| match d {
            0 => "exact",
            d if d > 0 => "over",
            _ => "short",
        }),
    })
}

pub(crate) fn fund_data(funds: &[FundMovement]) -> Value {
    let sum = |f: fn(&FundMovement) -> i64| signed(funds.iter().map(f).sum());
    json!({
        "funds": funds.iter().map(|f| json!({
            "name": f.name,
            "restricted": f.restricted,
            "opening": signed(f.opening),
            "received": signed(f.received),
            "spent": signed(f.spent),
            "transferred": signed(f.transferred),
            "closing": signed(f.closing),
        })).collect::<Vec<_>>(),
        "total": {
            "opening": sum(|f| f.opening),
            "received": sum(|f| f.received),
            "spent": sum(|f| f.spent),
            "transferred": sum(|f| f.transferred),
            "closing": sum(|f| f.closing),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::quarters;

    #[test]
    fn quarters_follow_the_academic_year() {
        let q = quarters("2026-08-10", "2026-12-18", "2026-08-01", Some("2027-07-31")).unwrap();
        let days: Vec<_> = q.iter().map(|p| (p.from.as_str(), p.to.as_str())).collect();
        assert_eq!(
            days,
            [("2026-08-01", "2026-10-31"), ("2026-11-01", "2026-12-18")]
        );
    }
}
