// SPDX-License-Identifier: GPL-3.0-or-later
//! What every spreadsheet import needs: opening the file, reading its cells,
//! and finding which member a row is about.

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;

use calamine::{open_workbook_auto_from_rs, Data, Range, Sheets};
use rusqlite::Connection;
use serde::Serialize;

use crate::common::{rule, AppError, Res};
use crate::store::sha256;

const MAX_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub index: u32,
    /// `B: Student ID`
    pub label: String,
}

/// A spreadsheet file, and the fingerprint of its bytes.
pub(crate) fn open(path: &Path) -> Res<(String, Sheets<Cursor<Vec<u8>>>)> {
    if fs::metadata(path)?.len() > MAX_BYTES {
        return Err(rule("The file is larger than 10 MB."));
    }
    let bytes = fs::read(path)?;
    let hash = sha256(&bytes);
    let book = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(unreadable)?;
    Ok((hash, book))
}

pub(crate) fn unreadable(e: calamine::Error) -> AppError {
    rule(format!(
        "This file can't be read as a spreadsheet. Save it as an Excel workbook (.xlsx) first. ({e})"
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Cell {
    Blank,
    /// Centavos, 0 or more.
    Amount(i64),
    Unreadable(String),
}

pub(crate) fn text(range: &Range<Data>, row: u32, col: u32) -> String {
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

pub(crate) fn amount(range: &Range<Data>, row: u32, col: u32) -> Cell {
    let shown = text(range, row, col);
    if shown.is_empty() {
        return Cell::Blank;
    }
    let plain: String = shown
        .trim_start_matches(['₱', 'P', 'p', 'H', 'h'])
        .chars()
        .filter(|c| *c != ',' && *c != ' ')
        .collect();
    match plain.parse::<f64>() {
        Ok(n) if (0.0..1e9).contains(&n) => Cell::Amount((n * 100.0).round() as i64),
        _ => Cell::Unreadable(shown),
    }
}

/// `0` to `A`, `26` to `AA`.
pub(crate) fn letters(mut col: u32) -> String {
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
pub(crate) fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A name without its order, initials, suffix, or the tilde of an ñ:
/// `Cruz, Ana M. Jr.` and `Ana Cruz` are both `ana cruz`.
pub(crate) fn name_key(name: &str) -> String {
    let plain = name.to_lowercase().replace('ñ', "n");
    let mut words: Vec<&str> = plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1 && !["jr", "sr", "ii", "iii", "iv"].contains(w))
        .collect();
    words.sort_unstable();
    words.join(" ")
}

/// `B: Student ID`
pub(crate) fn column_label(col: u32, title: &str) -> String {
    if title.is_empty() {
        format!("Column {}", letters(col))
    } else {
        format!("{}: {title}", letters(col))
    }
}

// ---------------------------------------------------------------------------
// The members
// ---------------------------------------------------------------------------

/// Members by squashed ID and by name. `None` when two share it.
pub(crate) struct Members {
    pub(crate) by_id: HashMap<String, Option<i64>>,
    pub(crate) by_name: HashMap<String, Option<i64>>,
}

pub(crate) fn members(conn: &Connection) -> Res<Members> {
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
    pub(crate) fn find(&self, id: &str, name: &str) -> Option<(i64, &'static str)> {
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
