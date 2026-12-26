// SPDX-License-Identifier: GPL-3.0-or-later
//! The semester's development plan: its projects by committee, each with a
//! budget and the funds it charges. Adopting the plan sets those budgets.
//! Every project still needs its own resolution before money is released.

use std::collections::BTreeSet;

use orgfin_db::rules;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cash::Share;
use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, semester_label,
    total, Res, Semester,
};
use crate::documents::{self, signatory, InCharge, Issued};
use crate::expenses::LineInput;
use crate::notes::full_page;
use crate::render;
use crate::resolutions::{activity_dates, authorizes, check_fund, ProjectInput};
use crate::store::Store;
use crate::text::{long_date, php, quantity};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemInput {
    /// Set when editing a project that is already on the plan.
    pub id: Option<i64>,
    /// Empty for what belongs to no committee.
    pub committee: Option<String>,
    #[serde(flatten)]
    pub details: ProjectInput,
    pub lines: Vec<LineInput>,
    /// Adds the contingency. OrgFin computes its amount.
    pub contingency: bool,
    pub shares: Vec<Share>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub id: i64,
    pub committee: Option<String>,
    #[serde(flatten)]
    pub details: ProjectInput,
    pub lines: Vec<LineInput>,
    pub contingency: i64,
    pub shares: Vec<Share>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanFund {
    pub id: i64,
    pub name: String,
    pub planned: i64,
    pub cash: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub adopted_on: Option<String>,
    pub resolution: Option<String>,
    /// The printed plan, once it is made.
    pub document: Option<Issued>,
    /// In the plan's order.
    pub committees: Vec<String>,
    pub items: Vec<PlanItem>,
    /// The funds the plan charges.
    pub funds: Vec<PlanFund>,
    pub total: i64,
}

pub fn plan(conn: &Connection) -> Res<Plan> {
    let sem = open_semester(conn)?;
    let head: Option<(Option<String>, Option<i64>, Option<String>)> = conn
        .query_row(
            "SELECT v.adopted_on, v.document_id, d.number FROM dev_plan v
               LEFT JOIN document d ON d.id = v.document_id WHERE v.semester_id = ?1",
            [sem.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (adopted_on, document, number) = head.unwrap_or_default();
    let resolution = match standing(conn, sem.id)? {
        Some(entry) => conn
            .query_row(
                "SELECT r.number FROM allocation_entry a JOIN resolution r ON r.id = a.resolution_id
                  WHERE a.id = ?1",
                [entry],
                |r| r.get(0),
            )
            .optional()?,
        None => None,
    };
    let committees = conn
        .prepare("SELECT name FROM committee WHERE semester_id = ?1 ORDER BY sort_order, id")?
        .query_map([sem.id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut items: Vec<PlanItem> = conn
        .prepare(
            "SELECT p.id, c.name, p.name, p.proposal_no, p.proponent_name, p.proponent_position,
                    p.starts_on, p.ends_on, p.plan_contingency
               FROM project p LEFT JOIN committee c ON c.id = p.committee_id
              WHERE p.semester_id = ?1 AND p.planned = 1 AND p.kind = 'activity'
              ORDER BY c.id IS NULL, c.sort_order, c.id, p.id",
        )?
        .query_map([sem.id], |r| {
            Ok(PlanItem {
                id: r.get(0)?,
                committee: r.get(1)?,
                details: ProjectInput {
                    name: r.get(2)?,
                    proposal_no: r.get(3)?,
                    proponent_name: r.get(4)?,
                    proponent_position: r.get(5)?,
                    starts_on: r.get(6)?,
                    ends_on: r.get(7)?,
                },
                lines: Vec::new(),
                contingency: r.get(8)?,
                shares: Vec::new(),
                total: 0,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut lines = conn.prepare(
        "SELECT particulars, quantity_milli, unit_cost, amount FROM project_budget_line
          WHERE project_id = ?1 ORDER BY line_no",
    )?;
    let mut shares = conn.prepare(
        "SELECT s.fund_id, s.amount FROM plan_share s JOIN fund f ON f.id = s.fund_id
          WHERE s.project_id = ?1 ORDER BY f.sort_order, f.id",
    )?;
    for i in &mut items {
        i.lines = lines
            .query_map([i.id], |r| {
                Ok(LineInput {
                    particulars: r.get(0)?,
                    quantity_milli: r.get(1)?,
                    unit_cost: r.get(2)?,
                    amount: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        i.shares = shares
            .query_map([i.id], |r| {
                Ok(Share {
                    fund_id: r.get(0)?,
                    amount: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        i.total = i.lines.iter().map(|l| l.amount).sum::<i64>() + i.contingency;
    }
    let funds = conn
        .prepare(
            "SELECT f.id, f.name, SUM(s.amount), b.balance
               FROM plan_share s JOIN project p ON p.id = s.project_id
               JOIN fund f ON f.id = s.fund_id JOIN fund_balance b ON b.fund_id = f.id
              WHERE p.semester_id = ?1 AND p.planned = 1 GROUP BY f.id ORDER BY f.sort_order, f.id",
        )?
        .query_map([sem.id], |r| {
            Ok(PlanFund {
                id: r.get(0)?,
                name: r.get(1)?,
                planned: r.get(2)?,
                cash: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Plan {
        adopted_on,
        resolution,
        document: document.zip(number).map(|(document_id, number)| Issued {
            document_id,
            number,
        }),
        committees,
        total: items.iter().map(|i| i.total).sum(),
        items,
        funds,
    })
}

/// The entry that holds the adopted plan's budgets, if one stands.
fn standing(conn: &Connection, semester: i64) -> Res<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT a.id FROM allocation_entry a
              WHERE a.semester_id = ?1 AND a.kind = 'dev_plan'
                AND NOT EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id)",
            [semester],
            |r| r.get(0),
        )
        .optional()?)
}

fn check_changeable(conn: &Connection, sem: &Semester) -> Res<()> {
    let adopted: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM dev_plan WHERE semester_id = ?1 AND adopted_on IS NOT NULL)",
        [sem.id],
        |r| r.get(0),
    )?;
    if adopted {
        return Err(rule(
            "The development plan is adopted. Reopen it to change it.",
        ));
    }
    Ok(())
}

/// The committee with this name, added when it is new.
fn committee(tx: &Transaction, sem: &Semester, name: &Option<String>) -> Res<Option<i64>> {
    let Some(name) = clean(name) else {
        return Ok(None);
    };
    let known = tx
        .query_row(
            "SELECT id FROM committee WHERE semester_id = ?1 AND name = ?2 COLLATE NOCASE",
            params![sem.id, name],
            |r| r.get(0),
        )
        .optional()?;
    if known.is_some() {
        return Ok(known);
    }
    tx.execute(
        "INSERT INTO committee (semester_id, name, sort_order)
         SELECT ?1, ?2, COALESCE(MAX(sort_order), 0) + 1 FROM committee WHERE semester_id = ?1",
        params![sem.id, name],
    )?;
    Ok(Some(tx.last_insert_rowid()))
}

fn drop_empty_committees(tx: &Transaction, sem: &Semester) -> Res<()> {
    tx.execute(
        "DELETE FROM committee WHERE semester_id = ?1
            AND NOT EXISTS (SELECT 1 FROM project WHERE committee_id = committee.id)",
        [sem.id],
    )?;
    Ok(())
}

/// Gives a committee another name.
pub fn rename_committee(conn: &mut Connection, from: &str, to: &str) -> Res<()> {
    let to = required("The committee's name", to)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    check_changeable(&tx, &sem)?;
    let taken: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM committee WHERE semester_id = ?1 AND name = ?2 COLLATE NOCASE
                           AND name <> ?3)",
        params![sem.id, to, from],
        |r| r.get(0),
    )?;
    if taken {
        return Err(rule(format!("There is already a committee named {to}.")));
    }
    let id: i64 = tx
        .query_row(
            "SELECT id FROM committee WHERE semester_id = ?1 AND name = ?2",
            params![sem.id, from],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule("That committee does not exist."))?;
    tx.execute(
        "UPDATE committee SET name = ?1 WHERE id = ?2",
        params![to, id],
    )?;
    audit(
        &tx,
        "rename_committee",
        "committee",
        Some(id),
        Some(json!(from)),
        Some(json!(to)),
    )?;
    tx.commit()?;
    Ok(())
}

/// Adds a project to the plan or changes one. A project that was already
/// added this semester under the same name joins the plan.
pub fn save_item(conn: &mut Connection, input: &ItemInput) -> Res<i64> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    check_changeable(&tx, &sem)?;
    let d = &input.details;
    let name = required("The project name", &d.name)?;
    let (starts, ends) = (clean(&d.starts_on), clean(&d.ends_on));
    activity_dates(&starts, &ends)?;

    let same: Option<(i64, bool)> = tx
        .query_row(
            "SELECT id, planned = 0 AND kind = 'activity' FROM project
              WHERE semester_id = ?1 AND name = ?2 COLLATE NOCASE AND id IS NOT ?3",
            params![sem.id, name, input.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let id = match (input.id, same) {
        (Some(id), None) => {
            let on_plan: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM project WHERE id = ?1 AND semester_id = ?2 AND planned = 1
                                   AND kind = 'activity')",
                [id, sem.id],
                |r| r.get(0),
            )?;
            if !on_plan {
                return Err(rule("That project is not on the development plan."));
            }
            id
        }
        (None, Some((id, true))) => {
            // Its budget by resolution would be counted twice.
            let budget: i64 = tx.query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM allocation_line WHERE project_id = ?1",
                [id],
                |r| r.get(0),
            )?;
            if budget != 0 {
                return Err(rule(format!(
                    "{name} already has a budget set by resolution, so it stays outside the plan."
                )));
            }
            id
        }
        (_, Some(_)) => {
            return Err(rule(format!("{name} is already a project this semester.")));
        }
        (None, None) => {
            tx.execute(
                "INSERT INTO project (semester_id, name, planned, created_at) VALUES (?1, ?2, 1, ?3)",
                params![sem.id, name, now()],
            )?;
            tx.last_insert_rowid()
        }
    };

    for l in &input.lines {
        required("Every line's particulars", &l.particulars)?;
        if l.amount <= 0 {
            return Err(rule("Every line's amount must be more than zero."));
        }
        if l.quantity_milli.is_some_and(|q| q <= 0) || l.unit_cost.is_some_and(|u| u < 0) {
            return Err(rule(
                "A quantity must be more than zero, and a unit cost can't be negative.",
            ));
        }
    }
    let budget = total(input.lines.iter().map(|l| l.amount))?;
    let extra = if input.contingency {
        let bp: i64 = tx.query_row("SELECT contingency_bp FROM org", [], |r| r.get(0))?;
        rules::contingency(budget, bp)
    } else {
        0
    };
    let whole = total([budget, extra])?;
    if total(input.shares.iter().map(|s| s.amount))? != whole {
        return Err(rule(format!(
            "The funds must add up to the budget of {}.",
            php(whole)
        )));
    }

    let committee = committee(&tx, &sem, &input.committee)?;
    tx.execute(
        "UPDATE project SET name = ?2, planned = 1, committee_id = ?3, proposal_no = ?4, proponent_name = ?5,
                            proponent_position = ?6, starts_on = ?7, ends_on = ?8, plan_contingency = ?9
          WHERE id = ?1",
        params![
            id,
            name,
            committee,
            clean(&d.proposal_no),
            clean(&d.proponent_name),
            clean(&d.proponent_position),
            starts,
            ends,
            extra
        ],
    )?;
    tx.execute(
        "DELETE FROM project_budget_line WHERE project_id = ?1",
        [id],
    )?;
    for (i, l) in input.lines.iter().enumerate() {
        tx.execute(
            "INSERT INTO project_budget_line (project_id, line_no, particulars, quantity_milli, unit_cost, amount)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                i as i64 + 1,
                l.particulars.trim(),
                l.quantity_milli,
                l.unit_cost,
                l.amount
            ],
        )?;
    }
    tx.execute("DELETE FROM plan_share WHERE project_id = ?1", [id])?;
    let mut seen = BTreeSet::new();
    for s in &input.shares {
        check_fund(&tx, sem.id, s.fund_id)?;
        if s.amount <= 0 {
            return Err(rule("Every fund's share must be more than zero."));
        }
        if !seen.insert(s.fund_id) {
            return Err(rule("A fund appears twice. Combine its shares."));
        }
        tx.execute(
            "INSERT INTO plan_share (project_id, fund_id, amount) VALUES (?1, ?2, ?3)",
            params![id, s.fund_id, s.amount],
        )?;
    }
    drop_empty_committees(&tx, &sem)?;
    audit(
        &tx,
        "save_plan_item",
        "project",
        Some(id),
        None,
        Some(serde_json::to_value(input)?),
    )?;
    tx.commit()?;
    Ok(id)
}

/// Takes a project off the plan. One that was already used stays among the
/// projects, without a planned budget. Returns whether it stayed.
pub fn remove_item(conn: &mut Connection, id: i64) -> Res<bool> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    check_changeable(&tx, &sem)?;
    let (name, used): (String, bool) = tx
        .query_row(
            "SELECT name, EXISTS (SELECT 1 FROM expense WHERE project_id = p.id)
                       OR EXISTS (SELECT 1 FROM allocation_line WHERE project_id = p.id)
               FROM project p WHERE id = ?1 AND semester_id = ?2 AND planned = 1 AND kind = 'activity'",
            [id, sem.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That project is not on the development plan."))?;
    tx.execute(
        "DELETE FROM project_budget_line WHERE project_id = ?1",
        [id],
    )?;
    tx.execute("DELETE FROM plan_share WHERE project_id = ?1", [id])?;
    if used {
        tx.execute(
            "UPDATE project SET planned = 0, plan_contingency = 0 WHERE id = ?1",
            [id],
        )?;
    } else {
        tx.execute("DELETE FROM project WHERE id = ?1", [id])?;
    }
    drop_empty_committees(&tx, &sem)?;
    audit(
        &tx,
        "remove_plan_item",
        "project",
        Some(id),
        Some(json!({ "name": name })),
        Some(json!({ "kept": used })),
    )?;
    tx.commit()?;
    Ok(used)
}

/// Sets the budget of every project on the plan. Returns its warnings: funds
/// with more set aside than they hold, which is usual before enrollment. With
/// `commit` false every check runs and nothing is saved.
pub fn adopt(
    conn: &mut Connection,
    date: &str,
    resolution: Option<i64>,
    commit: bool,
) -> Res<Vec<String>> {
    parse_date("The day it was adopted", date)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    check_changeable(&tx, &sem)?;
    let p = plan(&tx)?;
    if p.items.is_empty() {
        return Err(rule("Add the projects of the plan first."));
    }
    if let Some(id) = resolution {
        let adopted: String = tx
            .query_row(
                "SELECT adopted_on FROM resolution WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| rule("Choose the resolution."))?;
        check_order(
            "The resolution's adoption",
            &adopted,
            "The day it was adopted",
            date,
        )?;
    }
    for f in &p.funds {
        let (_, restricted) = check_fund(&tx, sem.id, f.id)?;
        let allowed = match resolution {
            Some(id) => authorizes(&tx, id, f.id)?,
            None => false,
        };
        if restricted && !allowed {
            return Err(rule(format!(
                "The plan uses {}, which is restricted. Choose a resolution that authorizes using it.",
                f.name
            )));
        }
    }
    tx.execute(
        "INSERT INTO dev_plan (semester_id, adopted_on) VALUES (?1, ?2)
         ON CONFLICT (semester_id) DO UPDATE SET adopted_on = excluded.adopted_on",
        params![sem.id, date],
    )?;
    let plan_id: i64 = tx.query_row(
        "SELECT id FROM dev_plan WHERE semester_id = ?1",
        [sem.id],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, resolution_id, dev_plan_id, created_at)
         VALUES (?1, 'dev_plan', ?2, ?3, ?4, ?5)",
        params![sem.id, date, resolution, plan_id, now()],
    )?;
    let entry = tx.last_insert_rowid();
    for i in &p.items {
        for s in &i.shares {
            tx.execute(
                "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount) VALUES (?1, ?2, ?3, ?4)",
                params![entry, i.id, s.fund_id, s.amount],
            )?;
        }
    }
    let mut warnings = Vec::new();
    for f in &p.funds {
        let (cash, free): (i64, i64) = tx.query_row(
            "SELECT cash, unallocated FROM fund_allocation WHERE fund_id = ?1",
            [f.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if free < 0 {
            warnings.push(format!(
                "{} holds {} and would have {} set aside, {} more than its cash.",
                f.name,
                php(cash),
                php(cash - free),
                php(-free)
            ));
        }
    }
    if commit {
        audit(
            &tx,
            "adopt_plan",
            "dev_plan",
            Some(plan_id),
            None,
            Some(
                json!({ "date": date, "resolution": resolution, "total": p.total, "entry": entry }),
            ),
        )?;
        tx.commit()?;
    }
    Ok(warnings)
}

/// Takes the adoption back, so the plan can be corrected and adopted again.
/// The budgets it set are undone with an opposite entry, and its printed copy
/// becomes void.
pub fn reopen(conn: &mut Connection, date: &str, reason: &str) -> Res<()> {
    let reason = required("A reason", reason)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let (plan_id, adopted, document): (i64, String, Option<i64>) = tx
        .query_row(
            "SELECT id, adopted_on, document_id FROM dev_plan
              WHERE semester_id = ?1 AND adopted_on IS NOT NULL",
            [sem.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| rule("The development plan is not adopted."))?;
    check_order("The adoption", &adopted, "The date", date)?;
    if let Some(entry) = standing(&tx, sem.id)? {
        tx.execute(
            "INSERT INTO allocation_entry (semester_id, kind, entry_date, resolution_id, reverses_id, memo, created_at)
             SELECT semester_id, 'reversal', ?2, resolution_id, id, ?3, ?4 FROM allocation_entry WHERE id = ?1",
            params![entry, date, reason, now()],
        )?;
        let undo = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount)
             SELECT ?1, project_id, fund_id, -amount FROM allocation_line WHERE entry_id = ?2 ORDER BY id",
            [undo, entry],
        )?;
    }
    if let Some(id) = document {
        void(&tx, id, date, "The development plan was reopened")?;
    }
    tx.execute(
        "UPDATE dev_plan SET adopted_on = NULL, document_id = NULL WHERE id = ?1",
        [plan_id],
    )?;
    audit(
        &tx,
        "reopen_plan",
        "dev_plan",
        Some(plan_id),
        Some(json!({ "adoptedOn": adopted })),
        Some(json!({ "date": date, "reason": reason })),
    )?;
    tx.commit()?;
    Ok(())
}

fn void(tx: &Transaction, document: i64, date: &str, reason: &str) -> Res<()> {
    tx.execute(
        "UPDATE document SET status = 'void', voided_on = max(?2, issued_on), void_reason = ?3
          WHERE id = ?1 AND status <> 'void'",
        params![document, date, reason],
    )?;
    Ok(())
}

/// Issues the printed plan. Making it again voids the earlier paper.
pub fn issue(
    conn: &mut Connection,
    store: &Store,
    date: &str,
    in_charge: &InCharge,
) -> Res<Issued> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let p = plan(&tx)?;
    let Some(adopted) = &p.adopted_on else {
        return Err(rule(
            "Adopt the plan first. Until then, print the draft instead.",
        ));
    };
    check_order("The adoption", adopted, "The date", date)?;
    let old = p.document.as_ref().map(|d| d.document_id);
    if let Some(id) = old {
        void(&tx, id, date, "Replaced by a newer copy")?;
    }
    let doc = documents::issue(&tx, store, "DP", &sem, date, old, |number| {
        paper(&tx, &sem, &p, number, date, in_charge)
    })?;
    tx.execute(
        "UPDATE dev_plan SET document_id = ?1 WHERE semester_id = ?2",
        [doc.document_id, sem.id],
    )?;
    audit(
        &tx,
        "issue_plan",
        "document",
        Some(doc.document_id),
        None,
        Some(json!({ "number": doc.number })),
    )?;
    tx.commit()?;
    Ok(doc)
}

/// The plan as it would print now, marked as a draft, to present before it is
/// adopted. Nothing is saved and no number is taken.
pub fn preview(conn: &mut Connection, store: &Store, date: &str) -> Res<Vec<u8>> {
    parse_date("The date", date)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let p = plan(&tx)?;
    if p.items.is_empty() {
        return Err(rule("Add the projects of the plan first."));
    }
    let mut data = paper(&tx, &sem, &p, "DRAFT", date, &InCharge::default())?;
    data["draft"] = json!(true);
    render::render(&tx, store, "plan", &data)
}

fn days(d: &ProjectInput) -> Option<String> {
    match (&d.starts_on, &d.ends_on) {
        (Some(a), Some(b)) if a != b => {
            let (first, last) = (long_date(a), long_date(b));
            // In one month, "October 10 to 11, 2026".
            Some(if a[..7] == b[..7] {
                let day = first.split(',').next().unwrap_or(&first);
                format!(
                    "{day} to {}",
                    last.split_once(' ').map_or(last.as_str(), |d| d.1)
                )
            } else {
                format!("{first} to {last}")
            })
        }
        (Some(a), _) | (None, Some(a)) => Some(long_date(a)),
        _ => None,
    }
}

fn paper(
    conn: &Connection,
    sem: &Semester,
    p: &Plan,
    number: &str,
    date: &str,
    in_charge: &InCharge,
) -> Res<Value> {
    let fund = |id: i64| {
        p.funds
            .iter()
            .find(|f| f.id == id)
            .map_or("", |f| f.name.as_str())
    };
    let mut groups: Vec<(Option<&String>, Vec<&PlanItem>)> = Vec::new();
    for i in &p.items {
        match groups.last_mut() {
            Some((name, items)) if *name == i.committee.as_ref() => items.push(i),
            _ => groups.push((i.committee.as_ref(), vec![i])),
        }
    }
    let item = |i: &PlanItem| {
        json!({
            "name": i.details.name,
            "days": days(&i.details),
            "funds": i.shares.iter().map(|s| json!({
                "name": fund(s.fund_id),
                // One fund pays for all of it, so the total says enough.
                "amount": (i.shares.len() > 1).then(|| php(s.amount)),
            })).collect::<Vec<_>>(),
            "lines": i.lines.iter().map(|l| json!({
                "particulars": match (l.quantity_milli, l.unit_cost) {
                    (Some(q), Some(u)) => format!("{} ({} @ {})", l.particulars, quantity(q), php(u)),
                    _ => l.particulars.clone(),
                },
                "amount": php(l.amount),
            })).collect::<Vec<_>>(),
            "contingency": (i.contingency > 0).then(|| php(i.contingency)),
            "total": php(i.total),
        })
    };
    let fees: Vec<(String, bool, String, i64)> = conn
        .prepare(
            "SELECT i.name, i.optional, f.name, p.amount FROM fee_item i
               JOIN fee_part p ON p.fee_item_id = i.id JOIN fund f ON f.id = p.fund_id
              WHERE i.semester_id = ?1 ORDER BY i.optional, i.sort_order, i.id, p.sort_order, p.id",
        )?
        .query_map([sem.id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    Ok(json!({
        "draft": false,
        "number": number,
        "date": long_date(date),
        "semester": semester_label(conn, sem)?,
        "adopted": p.adopted_on.as_deref().map(long_date),
        "resolution": p.resolution,
        "groups": groups.iter().map(|(name, items)| json!({
            "name": name,
            "total": php(items.iter().map(|i| i.total).sum()),
            "items": items.iter().map(|i| item(i)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "total": php(p.total),
        "funds": p.funds.iter().map(|f| json!({ "name": f.name, "amount": php(f.planned) })).collect::<Vec<_>>(),
        "fees": fees.iter().map(|(item, optional, fund, amount)| json!({
            "item": item, "optional": optional, "fund": fund, "amount": php(*amount),
        })).collect::<Vec<_>>(),
        "required": php(fees.iter().filter(|f| !f.1).map(|f| f.3).sum()),
        "signatories": {
            "prepared": signatory(conn, "treasurer", &in_charge.treasurer)?,
            "certified": signatory(conn, "auditor", &in_charge.auditor)?,
            "approved": signatory(conn, "president", &in_charge.president)?,
            "noted": signatory(conn, "adviser", &in_charge.adviser)?,
        },
        "letterhead": full_page(conn)?,
    }))
}
