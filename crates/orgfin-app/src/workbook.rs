// SPDX-License-Identifier: GPL-3.0-or-later
//! What every spreadsheet import needs: opening the file, reading its cells,
//! and finding which member a row is about.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::Path;

use calamine::{open_workbook_auto_from_rs, Data, Range, Sheets};
use rusqlite::Connection;
use serde::Serialize;

use crate::common::{rule, AppError, Res};
use crate::store::sha256;

const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// Excel and OpenDocument files are zips. A small one can unpack to far more
/// than the computer has memory for, so what is inside is measured first.
const MAX_UNPACKED: u64 = 50 * 1024 * 1024;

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
    if !unpacks_within(&bytes, MAX_UNPACKED) {
        return Err(rule(
            "This file holds too much to import. Copy only the list you need into a new workbook, then import that.",
        ));
    }
    let hash = sha256(&bytes);
    let book = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(unreadable)?;
    Ok((hash, book))
}

/// Whether everything in a zip fits in `limit` bytes. The sizes written in the
/// file are not trusted: it is unpacked, and nothing is kept. A file that is not
/// a zip, or a broken one, is left for the reader to refuse.
fn unpacks_within(bytes: &[u8], limit: u64) -> bool {
    let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes)) else {
        return true;
    };
    let mut left = limit;
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else {
            continue;
        };
        // What was unpacked before an error is not counted, and the reader
        // stops at the same place.
        let size = io::copy(&mut entry.take(left + 1), &mut io::sink()).unwrap_or(0);
        match left.checked_sub(size) {
            Some(rest) => left = rest,
            None => return false,
        }
    }
    true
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
    fn a_small_file_that_unpacks_to_a_lot_is_refused() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["a.xml", "b.xml"] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&[b' '; 60_000]).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        assert!(bytes.len() < 2_000);
        // Neither part is over the limit alone.
        assert!(!unpacks_within(&bytes, 100_000));
        assert!(unpacks_within(&bytes, 120_000));
        assert!(unpacks_within(b"an old .xls is not a zip", 1));
    }

    #[test]
    fn names_match_in_any_order() {
        for n in ["Cruz, Ana M. Jr.", "Ana Cruz", "CRUZ ANA", "Ana  M  Cruz"] {
            assert_eq!(name_key(n), "ana cruz", "{n}");
        }
        assert_eq!(name_key("Peña, Jo"), name_key("PENA JO"));
    }
}
