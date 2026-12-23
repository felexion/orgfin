// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading the fines sheet an organization already keeps in Excel: an IN and
//! an OUT column under each event's name, one student per row.
//!
//! [`preview`] reads the file and writes nothing. [`import`] reads the same
//! file again and records what the treasurer confirmed. A blank cell never
//! erases anything, and a fine that is paid, promised or waived is left alone.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::Path;

use calamine::{open_workbook_auto_from_rs, Data, Range, Reader};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{audit, open_semester, rule, Res};
use crate::fines::{
    event_named, find_event, member_name, put_mark, write_event, EventInput, MarkInput, Put,
};
use crate::store::sha256;
use crate::text::php;

const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// The fine for an event whose cells are all 0 or blank.
const USUAL_RATE: i64 = 50_00;

/// What the treasurer chose about the file. Anything left out is guessed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub sheet: Option<String>,
    pub id_column: Option<u32>,
    /// The whole name, or the last name when `first_name_column` is set.
    pub name_column: Option<u32>,
    pub first_name_column: Option<u32>,
    /// The three columns are the treasurer's choice, so none is guessed.
    #[serde(default)]
    pub chosen: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub index: u32,
    /// `B: Student ID`
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetEvent {
    /// Its IN column, which names it in [`EventChoice`].
    pub column: u32,
    pub name: String,
    pub rate: i64,
    /// Date of the event of this name that is already in OrgFin.
    pub existing_date: Option<String>,
    /// Students with something recorded, and misses among them.
    pub recorded: usize,
    pub misses: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetRow {
    /// As numbered in Excel.
    pub row: u32,
    pub student_id: String,
    pub name: String,
    pub member_id: Option<i64>,
    /// `id` or `name`.
    pub matched_by: Option<&'static str>,
    /// The fines in the cells that could be read.
    pub total: i64,
    /// What will not be imported, or looks wrong.
    pub problems: Vec<String>,
    /// Cells that differ from what OrgFin has now.
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// Of the file's bytes, so what is imported is what was looked at.
    pub hash: String,
    pub sheets: Vec<String>,
    pub layout: Layout,
    pub columns: Vec<Column>,
    pub events: Vec<SheetEvent>,
    pub rows: Vec<SheetRow>,
}

// ---------------------------------------------------------------------------
// The file
// ---------------------------------------------------------------------------

struct Block {
    name: String,
    in_col: u32,
    out_col: u32,
    rate: i64,
}

struct Line {
    row: u32,
    id: String,
    name: String,
    /// One pair for each block.
    cells: Vec<(Cell, Cell)>,
    /// The sheet's own TOTAL.
    total: Cell,
}

struct Parsed {
    hash: String,
    sheets: Vec<String>,
    layout: Layout,
    columns: Vec<Column>,
    blocks: Vec<Block>,
    lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Cell {
    Blank,
    /// Centavos, 0 or more.
    Amount(i64),
    Unreadable(String),
}

fn text(range: &Range<Data>, row: u32, col: u32) -> String {
    match range.get_value((row, col)) {
        None | Some(Data::Empty) => String::new(),
        // An ID typed as a number: 20260001, not 20260001.0.
        Some(Data::Float(n)) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{n:.0}"),
        Some(v) => v
            .to_string()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn amount(range: &Range<Data>, row: u32, col: u32) -> Cell {
    let shown = text(range, row, col);
    if shown.is_empty() {
        return Cell::Blank;
    }
    let plain: String = shown
        .trim_start_matches(['₱', 'P'])
        .chars()
        .filter(|c| *c != ',' && *c != ' ')
        .collect();
    match plain.parse::<f64>() {
        Ok(n) if (0.0..1e9).contains(&n) => Cell::Amount((n * 100.0).round() as i64),
        _ => Cell::Unreadable(shown),
    }
}

/// `0` to `A`, `26` to `AA`.
fn letters(mut col: u32) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    out.reverse();
    String::from_utf8_lossy(&out).into_owned()
}

/// Lowercase letters and digits only.
fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A name without its order, initials, suffix, or the tilde of an ñ:
/// `Cruz, Ana M. Jr.` and `Ana Cruz` are both `ana cruz`.
fn name_key(name: &str) -> String {
    let plain = name.to_lowercase().replace('ñ', "n");
    let mut words: Vec<&str> = plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1 && !["jr", "sr", "ii", "iii", "iv"].contains(w))
        .collect();
    words.sort_unstable();
    words.join(" ")
}

fn is_in(s: &str) -> bool {
    matches!(squash(s).as_str(), "in" | "signin" | "timein")
}

fn is_out(s: &str) -> bool {
    matches!(squash(s).as_str(), "out" | "signout" | "timeout")
}

fn parse(path: &Path, wanted: &Layout, members: &Members) -> Res<Parsed> {
    if fs::metadata(path)?.len() > MAX_BYTES {
        return Err(rule("The file is larger than 10 MB."));
    }
    let bytes = fs::read(path)?;
    let hash = sha256(&bytes);
    let unreadable = |e: calamine::Error| {
        rule(format!(
            "This file can't be read as a spreadsheet. Save it as an Excel workbook (.xlsx) first. ({e})"
        ))
    };
    let mut book = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(unreadable)?;
    let sheets = book.sheet_names();
    // Without a choice, the first sheet that looks like a fines sheet.
    let tried: Vec<String> = match &wanted.sheet {
        Some(s) => vec![s.clone()],
        None => sheets.clone(),
    };
    for sheet in tried {
        let range = book.worksheet_range(&sheet).map_err(unreadable)?;
        let Some((head, blocks)) = find_events(&range) else {
            continue;
        };
        let layout = Layout {
            sheet: Some(sheet),
            ..wanted.clone()
        };
        return Ok(read(hash, sheets, layout, &range, head, blocks, members));
    }
    Err(rule(
        "No IN and OUT columns were found. The sheet needs a row with IN and OUT under each event's name.",
    ))
}

/// The row that says IN and OUT, and the events above it.
fn find_events(range: &Range<Data>) -> Option<(u32, Vec<Block>)> {
    let (start, end) = (range.start()?, range.end()?);
    for row in start.0..=end.0.min(start.0 + 30) {
        let mut blocks = Vec::new();
        let mut col = start.1;
        while col < end.1 {
            if is_in(&text(range, row, col)) && is_out(&text(range, row, col + 1)) {
                // A merged cell keeps its text in its first column.
                let name = row.checked_sub(1).map_or(String::new(), |above| {
                    let left = text(range, above, col);
                    if left.is_empty() {
                        text(range, above, col + 1)
                    } else {
                        left
                    }
                });
                blocks.push(Block {
                    name,
                    in_col: col,
                    out_col: col + 1,
                    rate: 0,
                });
                col += 1;
            }
            col += 1;
        }
        if !blocks.is_empty() {
            return Some((row, blocks));
        }
    }
    None
}

fn read(
    hash: String,
    sheets: Vec<String>,
    mut layout: Layout,
    range: &Range<Data>,
    head: u32,
    mut blocks: Vec<Block>,
    members: &Members,
) -> Parsed {
    let (first_col, last_col) = (
        range.start().map_or(0, |s| s.1),
        range.end().map_or(0, |e| e.1),
    );
    let last_row = range.end().map_or(head, |e| e.0);
    let title = |col: u32| {
        let own = text(range, head, col);
        match head.checked_sub(1) {
            Some(above) if own.is_empty() => text(range, above, col),
            _ => own,
        }
    };
    let total_col = (first_col..=last_col).find(|&c| squash(&title(c)) == "total");
    let taken =
        |c: u32| Some(c) == total_col || blocks.iter().any(|b| c == b.in_col || c == b.out_col);
    let rows = head + 1..=last_row;
    let free: Vec<u32> = (first_col..=last_col)
        .filter(|&c| !taken(c) && rows.clone().any(|r| !text(range, r, c).is_empty()))
        .collect();
    if !layout.chosen {
        guess(&mut layout, &free, &title, members, |c| {
            rows.clone().map(|r| text(range, r, c)).collect()
        });
    }
    for b in &mut blocks {
        // The fine is the amount its cells show most.
        let mut seen: HashMap<i64, usize> = HashMap::new();
        for r in rows.clone() {
            for c in [b.in_col, b.out_col] {
                if let Cell::Amount(n @ 1..) = amount(range, r, c) {
                    *seen.entry(n).or_default() += 1;
                }
            }
        }
        b.rate = seen
            .into_iter()
            .max_by_key(|&(n, times)| (times, std::cmp::Reverse(n)))
            .map_or(USUAL_RATE, |(n, _)| n);
    }
    let get = |r: u32, c: Option<u32>| c.map_or(String::new(), |c| text(range, r, c));
    let lines = rows
        .map(|r| Line {
            row: r + 1,
            id: get(r, layout.id_column),
            name: match (get(r, layout.name_column), get(r, layout.first_name_column)) {
                (last, first) if first.is_empty() => last,
                (last, first) if last.is_empty() => first,
                (last, first) => format!("{last}, {first}"),
            },
            cells: blocks
                .iter()
                .map(|b| (amount(range, r, b.in_col), amount(range, r, b.out_col)))
                .collect(),
            total: total_col.map_or(Cell::Blank, |c| amount(range, r, c)),
        })
        .filter(|l| {
            !l.id.is_empty()
                || !l.name.is_empty()
                || l.cells.iter().any(|c| *c != (Cell::Blank, Cell::Blank))
        })
        .collect();
    Parsed {
        hash,
        sheets,
        columns: free
            .iter()
            .map(|&c| Column {
                index: c,
                label: match title(c) {
                    t if t.is_empty() => format!("Column {}", letters(c)),
                    t => format!("{}: {t}", letters(c)),
                },
            })
            .collect(),
        layout,
        blocks,
        lines,
    }
}

/// Finds the student columns: by the members they name, then by their titles.
fn guess(
    layout: &mut Layout,
    free: &[u32],
    title: &dyn Fn(u32) -> String,
    members: &Members,
    values: impl Fn(u32) -> Vec<String>,
) {
    let most = |hit: &dyn Fn(&str) -> bool| {
        free.iter()
            .map(|&c| (values(c).iter().filter(|v| hit(v)).count(), c))
            .filter(|&(n, _)| n > 0)
            .max_by_key(|&(n, c)| (n, std::cmp::Reverse(c)))
            .map(|(_, c)| c)
    };
    let titled = |words: &[&str]| {
        free.iter().copied().find(|&c| {
            let t = title(c).to_lowercase();
            words.iter().any(|w| t.contains(w))
        })
    };
    layout.id_column = most(&|v| members.by_id.contains_key(&squash(v)))
        .or_else(|| {
            titled(&[
                "student id",
                "id no",
                "id number",
                "student no",
                "student number",
            ])
        })
        .or_else(|| free.iter().copied().find(|&c| squash(&title(c)) == "id"));
    layout.name_column = most(&|v| members.by_name.contains_key(&name_key(v)));
    layout.first_name_column = None;
    if layout.name_column.is_none() {
        layout.first_name_column = titled(&["first name", "given name"]);
        layout.name_column = titled(&["last name", "surname", "family name"]).or_else(|| {
            free.iter().copied().find(|&c| {
                Some(c) != layout.first_name_column && title(c).to_lowercase().contains("name")
            })
        });
    }
}

// ---------------------------------------------------------------------------
// The members
// ---------------------------------------------------------------------------

/// Members by squashed ID and by name. `None` when two share it.
struct Members {
    by_id: HashMap<String, Option<i64>>,
    by_name: HashMap<String, Option<i64>>,
}

fn members(conn: &Connection) -> Res<Members> {
    let mut m = Members {
        by_id: HashMap::new(),
        by_name: HashMap::new(),
    };
    fn add(map: &mut HashMap<String, Option<i64>>, key: String, id: i64) {
        if !key.is_empty() {
            map.entry(key)
                .and_modify(|e| {
                    if *e != Some(id) {
                        *e = None;
                    }
                })
                .or_insert(Some(id));
        }
    }
    let mut stmt = conn.prepare(
        "SELECT id, COALESCE(student_id, ''), last_name, first_name, COALESCE(middle_name, '')
           FROM member WHERE anonymized_at IS NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (id, student, last, first, middle) = row?;
        add(&mut m.by_id, squash(&student), id);
        add(&mut m.by_name, name_key(&format!("{last} {first}")), id);
        add(
            &mut m.by_name,
            name_key(&format!("{last} {first} {middle}")),
            id,
        );
    }
    Ok(m)
}

impl Members {
    fn find(&self, id: &str, name: &str) -> Option<(i64, &'static str)> {
        if let Some(Some(m)) = self.by_id.get(&squash(id)) {
            return Some((*m, "id"));
        }
        // An ID that OrgFin does not know may be mistyped in either place, so
        // the name still counts, and the preview says it was the name.
        self.by_name
            .get(&name_key(name))
            .copied()
            .flatten()
            .map(|m| (m, "name"))
    }
}

// ---------------------------------------------------------------------------
// Looking and importing
// ---------------------------------------------------------------------------

/// Whether a cell is a miss, or why it can't be used.
fn missed(cell: &Cell, rate: i64) -> Result<Option<bool>, String> {
    match cell {
        Cell::Blank => Ok(None),
        Cell::Amount(0) => Ok(Some(false)),
        Cell::Amount(n) if *n == rate => Ok(Some(true)),
        Cell::Amount(n) => Err(format!(
            "{} is not this event's fine of {}",
            php(*n),
            php(rate)
        )),
        Cell::Unreadable(t) => Err(format!("\"{t}\" is not an amount")),
    }
}

fn shown(missed: Option<bool>, rate: i64) -> String {
    match missed {
        None => "blank".into(),
        Some(false) => "0".into(),
        Some(true) => php(rate),
    }
}

pub fn preview(conn: &Connection, path: &Path, layout: &Layout) -> Res<Preview> {
    let sem = open_semester(conn)?;
    let members = members(conn)?;
    let mut p = parse(path, layout, &members)?;
    let mut known = Vec::with_capacity(p.blocks.len());
    for b in &mut p.blocks {
        let event = match event_named(conn, sem.id, &b.name)? {
            Some(id) => Some(find_event(conn, id)?),
            None => None,
        };
        if let Some(e) = &event {
            b.rate = e.rate;
        }
        known.push(event);
    }
    let mut now = conn.prepare(
        "SELECT missed_sign_in, missed_sign_out FROM fine WHERE fine_event_id = ?1 AND member_id = ?2",
    )?;
    let mut counts = vec![(0, 0); p.blocks.len()];
    let mut first_seen: HashMap<i64, u32> = HashMap::new();
    let mut rows = Vec::with_capacity(p.lines.len());
    for l in &p.lines {
        let mut problems = Vec::new();
        let mut changes = Vec::new();
        let mut found = members.find(&l.id, &l.name);
        if let Some((m, _)) = found {
            if let Some(row) = first_seen.get(&m) {
                problems.push(format!(
                    "Same student as row {row}, so this row is left out"
                ));
                found = None;
            } else {
                first_seen.insert(m, l.row);
            }
        }
        let mut total = 0;
        for (i, (b, (cell_in, cell_out))) in p.blocks.iter().zip(&l.cells).enumerate() {
            let mut pair = [None, None];
            for (k, (cell, side)) in [(cell_in, "IN"), (cell_out, "OUT")].into_iter().enumerate() {
                match missed(cell, b.rate) {
                    Ok(v) => pair[k] = v,
                    Err(why) => problems.push(format!("{} {side}: {why}", b.name)),
                }
            }
            let misses = pair.iter().filter(|v| **v == Some(true)).count();
            total += misses as i64 * b.rate;
            if pair != [None, None] {
                counts[i].0 += 1;
                counts[i].1 += misses;
            }
            if let (Some(e), Some((m, _))) = (&known[i], found) {
                let old: Option<[Option<bool>; 2]> = now
                    .query_row(params![e.id, m], |r| Ok([r.get(0)?, r.get(1)?]))
                    .optional()?;
                let old = old.unwrap_or_default();
                for (k, side) in ["IN", "OUT"].into_iter().enumerate() {
                    if old[k].is_some() && pair[k].is_some() && old[k] != pair[k] {
                        changes.push(format!(
                            "{} {side}: {} becomes {}",
                            b.name,
                            shown(old[k], b.rate),
                            shown(pair[k], b.rate)
                        ));
                    }
                }
            }
        }
        if let Cell::Amount(n) = l.total {
            if n != total {
                problems.push(format!(
                    "The file's total is {}, but its cells add up to {}",
                    php(n),
                    php(total)
                ));
            }
        }
        rows.push(SheetRow {
            row: l.row,
            student_id: l.id.clone(),
            name: l.name.clone(),
            member_id: found.map(|f| f.0),
            matched_by: found.map(|f| f.1),
            total,
            problems,
            changes,
        });
    }
    Ok(Preview {
        hash: p.hash,
        sheets: p.sheets,
        layout: p.layout,
        columns: p.columns,
        events: p
            .blocks
            .into_iter()
            .zip(known)
            .zip(counts)
            .map(|((b, e), (recorded, misses))| SheetEvent {
                column: b.in_col,
                name: b.name,
                rate: b.rate,
                existing_date: e.map(|e| e.date),
                recorded,
                misses,
            })
            .collect(),
        rows,
    })
}

/// One event to import, under the name and date the treasurer confirmed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventChoice {
    pub column: u32,
    pub name: String,
    /// Not used when an event of this name exists already.
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportInput {
    pub hash: String,
    pub layout: Layout,
    pub events: Vec<EventChoice>,
    /// Excel row and the member it belongs to. Other rows are left out.
    pub rows: Vec<(u32, i64)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub new_events: usize,
    /// Cells pairs written: one member at one event.
    pub written: usize,
    /// Left as they were, such as `Cruz, Ana: 1st General Assembly, already paid`.
    pub kept: Vec<String>,
}

pub fn import(conn: &mut Connection, path: &Path, input: &ImportInput) -> Res<Imported> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let p = parse(path, &input.layout, &members(&tx)?)?;
    if p.hash != input.hash {
        return Err(rule(
            "The file changed since you looked at it. Choose it again.",
        ));
    }
    if input.events.is_empty() {
        return Err(rule("Choose at least one event."));
    }
    if input.rows.is_empty() {
        return Err(rule("No row is matched to a member."));
    }
    let lines: HashMap<u32, &Line> = p.lines.iter().map(|l| (l.row, l)).collect();
    let mut seen = HashSet::new();
    let mut out = Imported {
        new_events: 0,
        written: 0,
        kept: Vec::new(),
    };
    let mut events = Vec::with_capacity(input.events.len());
    for c in &input.events {
        let (i, block) = p
            .blocks
            .iter()
            .enumerate()
            .find(|(_, b)| b.in_col == c.column)
            .ok_or_else(|| rule("An event is no longer in the file. Choose the file again."))?;
        let id = match event_named(&tx, sem.id, &c.name)? {
            Some(id) => id,
            None => {
                out.new_events += 1;
                write_event(
                    &tx,
                    &EventInput {
                        id: None,
                        name: c.name.clone(),
                        date: c.date.clone(),
                        rate: block.rate,
                    },
                )?
            }
        };
        let event = find_event(&tx, id)?;
        if events
            .iter()
            .any(|(_, e): &(usize, crate::fines::Event)| e.id == id)
        {
            return Err(rule(format!(
                "Two events in the file are called {}. Rename one of them.",
                event.name
            )));
        }
        events.push((i, event));
    }
    let mut old = tx.prepare(
        "SELECT missed_sign_in, missed_sign_out FROM fine WHERE fine_event_id = ?1 AND member_id = ?2",
    )?;
    for &(row, member) in &input.rows {
        let name = member_name(&tx, member)?;
        if !seen.insert(member) {
            return Err(rule(format!(
                "{name} is matched to two rows. Keep only one of them."
            )));
        }
        let line = lines
            .get(&row)
            .ok_or_else(|| rule(format!("Row {row} is not in the file.")))?;
        for (i, event) in &events {
            let (a, b) = &line.cells[*i];
            // An unreadable cell was pointed out in the preview.
            let new = [a, b].map(|c| missed(c, event.rate).unwrap_or(None));
            if new == [None, None] {
                continue;
            }
            let was: [Option<bool>; 2] = old
                .query_row(params![event.id, member], |r| Ok([r.get(0)?, r.get(1)?]))
                .optional()?
                .unwrap_or_default();
            let mark = MarkInput {
                member_id: member,
                missed_in: new[0].or(was[0]),
                missed_out: new[1].or(was[1]),
            };
            match put_mark(&tx, event.id, &mark)? {
                Put::Same => {}
                Put::Written => out.written += 1,
                Put::Kept(why) => out.kept.push(format!("{name}: {}, {why}", event.name)),
            }
        }
    }
    drop(old);
    audit(
        &tx,
        "import_fines",
        "semester",
        Some(sem.id),
        None,
        Some(json!({
            "sha256": input.hash,
            "events": input.events,
            "rows": input.rows.len(),
            "written": out.written,
            "kept": out.kept.len(),
        })),
    )?;
    tx.commit()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_lettered_as_in_excel() {
        assert_eq!(letters(0), "A");
        assert_eq!(letters(25), "Z");
        assert_eq!(letters(26), "AA");
        assert_eq!(letters(701), "ZZ");
        assert_eq!(letters(702), "AAA");
    }

    #[test]
    fn names_match_in_any_order() {
        for n in ["Cruz, Ana M. Jr.", "Ana Cruz", "CRUZ ANA", "Ana  M  Cruz"] {
            assert_eq!(name_key(n), "ana cruz", "{n}");
        }
        assert_eq!(name_key("Peña, Jo"), name_key("PENA JO"));
    }
}
