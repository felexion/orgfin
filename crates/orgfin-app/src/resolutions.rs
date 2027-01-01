// SPDX-License-Identifier: GPL-3.0-or-later
//! Resolutions, projects and allocations by resolution.

use std::collections::BTreeSet;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{
    audit, check_order, clean, now, open_semester, parse_date, required, rule, total, Res, Semester,
};
use crate::text::php;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionInput {
    pub id: Option<i64>,
    pub number: String,
    pub title: String,
    pub adopted_on: String,
    pub sponsor_name: Option<String>,
    pub sponsor_position: Option<String>,
    pub notes: Option<String>,
    /// Restricted funds the resolution explicitly authorizes drawing on.
    pub authorized_funds: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub id: i64,
    pub number: String,
    pub title: String,
    pub adopted_on: String,
    pub sponsor_name: Option<String>,
    pub sponsor_position: Option<String>,
    pub notes: Option<String>,
    pub authorized_funds: Vec<i64>,
    /// Cited by an allocation, an issued DV or the journal: locked.
    pub in_use: bool,
    /// The live expense it releases, if any.
    pub expense_id: Option<i64>,
}

fn in_use(conn: &Connection, id: i64) -> Res<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM allocation_entry WHERE resolution_id = ?1)
             OR EXISTS (SELECT 1 FROM journal_entry WHERE resolution_id = ?1)
             OR EXISTS (SELECT 1 FROM expense WHERE resolution_id = ?1 AND dv_document_id IS NOT NULL)",
        [id],
        |r| r.get(0),
    )?)
}

pub fn list_resolutions(conn: &Connection) -> Res<Vec<Resolution>> {
    let sem = open_semester(conn)?;
    let mut rows: Vec<Resolution> = conn
        .prepare(
            "SELECT r.id, r.number, r.title, r.adopted_on, r.sponsor_name, r.sponsor_position, r.notes,
                    (SELECT x.id FROM expense x WHERE x.resolution_id = r.id AND x.cancelled_on IS NULL)
               FROM resolution r WHERE r.academic_year_id = ?1 ORDER BY r.adopted_on DESC, r.id DESC",
        )?
        .query_map([sem.ay_id], |r| {
            Ok(Resolution {
                id: r.get(0)?,
                number: r.get(1)?,
                title: r.get(2)?,
                adopted_on: r.get(3)?,
                sponsor_name: r.get(4)?,
                sponsor_position: r.get(5)?,
                notes: r.get(6)?,
                expense_id: r.get(7)?,
                authorized_funds: Vec::new(),
                in_use: false,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut funds =
        conn.prepare("SELECT fund_id FROM resolution_authorized_fund WHERE resolution_id = ?1")?;
    for r in &mut rows {
        r.authorized_funds = funds
            .query_map([r.id], |x| x.get(0))?
            .collect::<Result<_, _>>()?;
        r.in_use = in_use(conn, r.id)?;
    }
    Ok(rows)
}

/// Creates or edits a resolution. Once something cites it, it is locked.
pub fn save_resolution(conn: &mut Connection, input: &ResolutionInput) -> Res<i64> {
    let number = required("The resolution number", &input.number)?;
    let title = required("The title", &input.title)?;
    parse_date("The adoption date", &input.adopted_on)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let duplicate: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM resolution WHERE academic_year_id = ?1 AND number = ?2 AND id IS NOT ?3)",
        params![sem.ay_id, number, input.id],
        |r| r.get(0),
    )?;
    if duplicate {
        return Err(rule(format!(
            "Resolution No. {number}, s. {} is already recorded.",
            sem.ay_label
        )));
    }
    let id = match input.id {
        Some(id) => {
            if in_use(&tx, id)? {
                return Err(rule(
                    "This resolution is already cited by a budget, a transfer or a DV, so it can't be edited.",
                ));
            }
            let changed = tx.execute(
                "UPDATE resolution SET number = ?1, title = ?2, adopted_on = ?3, sponsor_name = ?4,
                        sponsor_position = ?5, notes = ?6 WHERE id = ?7",
                params![
                    number,
                    title,
                    input.adopted_on,
                    clean(&input.sponsor_name),
                    clean(&input.sponsor_position),
                    clean(&input.notes),
                    id
                ],
            )?;
            if changed == 0 {
                return Err(rule("That resolution does not exist."));
            }
            tx.execute(
                "DELETE FROM resolution_authorized_fund WHERE resolution_id = ?1",
                [id],
            )?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO resolution (academic_year_id, number, title, adopted_on, sponsor_name, sponsor_position, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    sem.ay_id,
                    number,
                    title,
                    input.adopted_on,
                    clean(&input.sponsor_name),
                    clean(&input.sponsor_position),
                    clean(&input.notes)
                ],
            )?;
            tx.last_insert_rowid()
        }
    };
    for &fund in &input.authorized_funds {
        check_fund(&tx, sem.id, fund)?;
        tx.execute(
            "INSERT OR IGNORE INTO resolution_authorized_fund (resolution_id, fund_id) VALUES (?1, ?2)",
            [id, fund],
        )?;
    }
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "save_resolution",
        "resolution",
        Some(id),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

/// A fund of the open semester: (name, restricted).
pub(crate) fn check_fund(conn: &Connection, semester: i64, fund: i64) -> Res<(String, bool)> {
    conn.query_row(
        "SELECT name, restricted FROM fund WHERE id = ?1 AND semester_id = ?2",
        [fund, semester],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| rule("That fund does not belong to the open semester."))
}

pub(crate) fn authorizes(conn: &Connection, resolution: i64, fund: i64) -> Res<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM resolution_authorized_fund WHERE resolution_id = ?1 AND fund_id = ?2)",
        [resolution, fund],
        |r| r.get(0),
    )?)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInput {
    pub name: String,
    pub proposal_no: Option<String>,
    pub proponent_name: Option<String>,
    pub proponent_position: Option<String>,
    pub starts_on: Option<String>,
    pub ends_on: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundUse {
    pub fund_id: i64,
    pub fund: String,
    pub allocated: i64,
    pub spent: i64,
    pub remaining: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: i64,
    #[serde(flatten)]
    pub details: ProjectInput,
    pub funds: Vec<FundUse>,
}

/// Adds a project. A purchase with no proposal needs only a name.
pub fn create_project(conn: &mut Connection, p: &ProjectInput) -> Res<i64> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let name = required("The project name", &p.name)?;
    let (starts, ends) = (clean(&p.starts_on), clean(&p.ends_on));
    activity_dates(&starts, &ends)?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM project WHERE semester_id = ?1 AND name = ?2 COLLATE NOCASE)",
        params![sem.id, name],
        |r| r.get(0),
    )?;
    if exists {
        return Err(rule(format!("{name} is already a project this semester.")));
    }
    tx.execute(
        "INSERT INTO project (semester_id, name, planned, proposal_no, proponent_name, proponent_position,
                              starts_on, ends_on, created_at)
         VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            sem.id,
            name,
            clean(&p.proposal_no),
            clean(&p.proponent_name),
            clean(&p.proponent_position),
            starts,
            ends,
            now()
        ],
    )?;
    let id = tx.last_insert_rowid();
    let after = serde_json::to_value(p)?;
    audit(
        &tx,
        "create_project",
        "project",
        Some(id),
        None,
        Some(after),
    )?;
    tx.commit()?;
    Ok(id)
}

pub(crate) fn activity_dates(starts: &Option<String>, ends: &Option<String>) -> Res<()> {
    if let Some(s) = starts {
        parse_date("The activity's first day", s)?;
    }
    if let Some(e) = ends {
        parse_date("The activity's last day", e)?;
    }
    if let (Some(s), Some(e)) = (starts, ends) {
        check_order("The activity's first day", s, "The activity's last day", e)?;
    }
    Ok(())
}

pub fn list_projects(conn: &Connection) -> Res<Vec<Project>> {
    let sem = open_semester(conn)?;
    let mut rows: Vec<Project> = conn
        .prepare(
            "SELECT id, name, proposal_no, proponent_name, proponent_position, starts_on, ends_on
               FROM project WHERE semester_id = ?1 AND kind = 'activity' ORDER BY name COLLATE NOCASE",
        )?
        .query_map([sem.id], |r| {
            Ok(Project {
                id: r.get(0)?,
                details: ProjectInput {
                    name: r.get(1)?,
                    proposal_no: r.get(2)?,
                    proponent_name: r.get(3)?,
                    proponent_position: r.get(4)?,
                    starts_on: r.get(5)?,
                    ends_on: r.get(6)?,
                },
                funds: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare(
        "SELECT p.fund_id, f.name, p.allocated, p.spent, p.remaining
           FROM project_fund_remaining p JOIN fund f ON f.id = p.fund_id
          WHERE p.project_id = ?1 ORDER BY f.sort_order, f.id",
    )?;
    for p in &mut rows {
        p.funds = stmt
            .query_map([p.id], |r| {
                Ok(FundUse {
                    fund_id: r.get(0)?,
                    fund: r.get(1)?,
                    allocated: r.get(2)?,
                    spent: r.get(3)?,
                    remaining: r.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?;
    }
    Ok(rows)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationLine {
    pub project_id: i64,
    pub fund_id: i64,
    /// Always positive; the kind says which way it goes.
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationInput {
    /// `allocate`: from the funds' unallocated balance to projects (one
    /// fund or several). `reallocate`: from projects back to
    /// unallocated.
    pub kind: String,
    pub date: String,
    pub resolution_id: i64,
    pub memo: Option<String>,
    pub lines: Vec<AllocationLine>,
}

/// Checks the resolution that an entry is based on. Refuses one of another
/// school year, and a `date` before its adoption. `what` names that date.
pub(crate) fn adopted_resolution(
    conn: &Connection,
    sem: &Semester,
    id: i64,
    what: &str,
    date: &str,
) -> Res<()> {
    let adopted: String = conn
        .query_row(
            "SELECT adopted_on FROM resolution WHERE id = ?1 AND academic_year_id = ?2",
            [id, sem.ay_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule("Choose the resolution."))?;
    check_order("The resolution's adoption", &adopted, what, date)
}

/// Posts an allocation and returns its warnings: funds now allocated beyond
/// their cash. The body adopted it, so it only warns; the cash check at DV
/// time is what blocks. With `commit` false every check runs and nothing is
/// saved, so the screen can show the warnings first.
pub fn allocate(conn: &mut Connection, input: &AllocationInput, commit: bool) -> Res<Vec<String>> {
    let sign = match input.kind.as_str() {
        "allocate" => 1,
        "reallocate" => -1,
        _ => return Err(rule("Choose to allocate or to return an allocation.")),
    };
    parse_date("The date", &input.date)?;
    if input.lines.is_empty() {
        return Err(rule("Add at least one line."));
    }
    total(input.lines.iter().map(|l| l.amount))?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    adopted_resolution(&tx, &sem, input.resolution_id, "The date", &input.date)?;
    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, resolution_id, memo, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            sem.id,
            input.kind,
            input.date,
            input.resolution_id,
            clean(&input.memo),
            now()
        ],
    )?;
    let id = tx.last_insert_rowid();
    let mut seen = BTreeSet::new();
    for l in &input.lines {
        if l.amount <= 0 {
            return Err(rule("Every amount must be more than zero."));
        }
        if !seen.insert((l.project_id, l.fund_id)) {
            return Err(rule(
                "The same project and fund appear twice. Combine the lines.",
            ));
        }
        let (fund, restricted) = check_fund(&tx, sem.id, l.fund_id)?;
        let project: String = tx
            .query_row(
                "SELECT name FROM project WHERE id = ?1 AND semester_id = ?2 AND kind = 'activity'",
                [l.project_id, sem.id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| rule("Choose a project of this semester."))?;
        if sign > 0 && restricted && !authorizes(&tx, input.resolution_id, l.fund_id)? {
            return Err(rule(format!(
                "{fund} is restricted, and this resolution is not marked as authorizing its use."
            )));
        }
        if sign < 0 {
            let remaining: i64 = tx
                .query_row(
                    "SELECT remaining FROM project_fund_remaining WHERE project_id = ?1 AND fund_id = ?2",
                    [l.project_id, l.fund_id],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            if l.amount > remaining {
                return Err(rule(format!(
                    "{project} has only {} left in {fund}, so {} can't be returned.",
                    php(remaining.max(0)),
                    php(l.amount)
                )));
            }
        }
        tx.execute(
            "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount) VALUES (?1, ?2, ?3, ?4)",
            params![id, l.project_id, l.fund_id, sign * l.amount],
        )?;
    }
    let mut warnings = Vec::new();
    if sign > 0 {
        let funds: BTreeSet<i64> = input.lines.iter().map(|l| l.fund_id).collect();
        for fund in funds {
            let (name, cash, unallocated): (String, i64, i64) = tx.query_row(
                "SELECT name, cash, unallocated FROM fund_allocation WHERE fund_id = ?1",
                [fund],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            if unallocated < 0 {
                warnings.push(format!(
                    "{name} holds {} but would have {} allocated, {} more than its cash.",
                    php(cash),
                    php(cash - unallocated),
                    php(-unallocated)
                ));
            }
        }
    }
    if commit {
        let after = serde_json::to_value(input)?;
        audit(
            &tx,
            "allocate",
            "allocation_entry",
            Some(id),
            None,
            Some(after),
        )?;
        tx.commit()?;
    }
    Ok(warnings)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationRow {
    pub id: i64,
    pub kind: String,
    pub date: String,
    pub resolution: Option<String>,
    pub memo: Option<String>,
    pub reversed: bool,
    pub lines: Vec<AllocationRowLine>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationRowLine {
    pub project: String,
    pub fund: String,
    pub amount: i64,
}

pub fn list_allocations(conn: &Connection) -> Res<Vec<AllocationRow>> {
    let sem = open_semester(conn)?;
    let mut rows: Vec<AllocationRow> = conn
        .prepare(
            "SELECT a.id, a.kind, a.entry_date, r.number, a.memo,
                    EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id)
               FROM allocation_entry a LEFT JOIN resolution r ON r.id = a.resolution_id
              WHERE a.semester_id = ?1 ORDER BY a.entry_date DESC, a.id DESC",
        )?
        .query_map([sem.id], |r| {
            Ok(AllocationRow {
                id: r.get(0)?,
                kind: r.get(1)?,
                date: r.get(2)?,
                resolution: r.get(3)?,
                memo: r.get(4)?,
                reversed: r.get(5)?,
                lines: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare(
        "SELECT p.name, f.name, l.amount FROM allocation_line l JOIN project p ON p.id = l.project_id
           JOIN fund f ON f.id = l.fund_id WHERE l.entry_id = ?1 ORDER BY l.id",
    )?;
    for a in &mut rows {
        a.lines = stmt
            .query_map([a.id], |r| {
                Ok(AllocationRowLine {
                    project: r.get(0)?,
                    fund: r.get(1)?,
                    amount: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
    }
    Ok(rows)
}

/// Undoes a mistyped allocation with its mirror. Both stay on record.
pub fn reverse_allocation(conn: &mut Connection, id: i64, date: &str, reason: &str) -> Res<i64> {
    let reason = required("A reason", reason)?;
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let (kind, resolution, entry_date, reversed): (String, Option<i64>, String, bool) = tx
        .query_row(
            "SELECT kind, resolution_id, entry_date,
                    EXISTS (SELECT 1 FROM allocation_entry v WHERE v.reverses_id = a.id)
               FROM allocation_entry a WHERE id = ?1 AND semester_id = ?2",
            [id, sem.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That allocation does not exist."))?;
    if kind == "reversal" || reversed {
        return Err(rule("That allocation is already undone."));
    }
    if kind == "petty_cash" {
        return Err(rule(
            "Undo this on the Petty Cash page. Cash moved with it.",
        ));
    }
    if kind == "dev_plan" {
        return Err(rule(
            "Reopen the development plan on the Projects page instead.",
        ));
    }
    let closed: bool = tx.query_row(
        "SELECT ?1 = 'closeout' OR EXISTS (
             SELECT 1 FROM expense x JOIN allocation_line l ON l.project_id = x.project_id
               JOIN expense_status s ON s.expense_id = x.id
              WHERE x.resolution_id = ?2 AND s.stage = 'closed' AND l.entry_id = ?3)",
        params![kind, resolution, id],
        |r| r.get(0),
    )?;
    if closed {
        return Err(rule(
            "The expense under this budget is closed and its leftover was returned, so the budget is final.",
        ));
    }
    check_order("The allocation", &entry_date, "The date", date)?;
    tx.execute(
        "INSERT INTO allocation_entry (semester_id, kind, entry_date, resolution_id, reverses_id, memo, created_at)
         VALUES (?1, 'reversal', ?2, ?3, ?4, ?5, ?6)",
        params![sem.id, date, resolution, id, reason, now()],
    )?;
    let new = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO allocation_line (entry_id, project_id, fund_id, amount)
         SELECT ?1, project_id, fund_id, -amount FROM allocation_line WHERE entry_id = ?2 ORDER BY id",
        [new, id],
    )?;
    audit(
        &tx,
        "reverse_allocation",
        "allocation_entry",
        Some(id),
        None,
        Some(json!({ "reversal": new, "reason": reason })),
    )?;
    tx.commit()?;
    Ok(new)
}
