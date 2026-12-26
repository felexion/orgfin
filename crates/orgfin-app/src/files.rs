// SPDX-License-Identifier: GPL-3.0-or-later
//! Files attached to a resolution, an expense or a petty cash voucher: the
//! signed resolution, the receipts. Stored by content like every other attachment, so they are part
//! of each backup.

use std::fs;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{audit, now, rule, Res};
use crate::store::Store;

const MAX: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    Resolution(i64),
    Expense(i64),
    Voucher(i64),
}

impl Target {
    /// Table, its link column, and the record's id.
    fn parts(self) -> (&'static str, &'static str, i64) {
        match self {
            Target::Resolution(id) => ("resolution", "resolution_id", id),
            Target::Expense(id) => ("expense", "expense_id", id),
            Target::Voucher(id) => ("petty_cash_voucher", "petty_cash_voucher_id", id),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordFile {
    pub id: i64,
    pub name: String,
    pub size_bytes: i64,
    pub added_at: String,
}

/// Reads a PDF, PNG or JPEG, told apart by its content and not by its name.
fn read_document(path: &Path) -> Res<(String, &'static str, Vec<u8>)> {
    let size = fs::metadata(path)?.len();
    if size > MAX {
        return Err(rule("The file is larger than 10 MB."));
    }
    let bytes = fs::read(path)?;
    let mime = if bytes.starts_with(b"%PDF-") {
        "application/pdf"
    } else {
        match imagesize::image_type(&bytes) {
            Ok(imagesize::ImageType::Png) => "image/png",
            Ok(imagesize::ImageType::Jpeg) => "image/jpeg",
            _ => return Err(rule("Choose a PDF, PNG or JPEG file.")),
        }
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    Ok((name, mime, bytes))
}

pub fn add(conn: &mut Connection, store: &Store, target: Target, path: &Path) -> Res<i64> {
    let (name, mime, bytes) = read_document(path)?;
    let (table, column, record) = target.parts();
    let tx = conn.transaction()?;
    let exists: bool = tx.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"),
        [record],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(rule("That record does not exist."));
    }
    let attachment = store.attach(&tx, &name, mime, &bytes)?;
    let twice: bool = tx.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM record_file
                             WHERE {column} = ?1 AND attachment_id = ?2 AND removed_at IS NULL)"
        ),
        [record, attachment],
        |r| r.get(0),
    )?;
    if twice {
        return Err(rule(format!("{name} is already attached here.")));
    }
    tx.execute(
        &format!("INSERT INTO record_file (attachment_id, {column}, file_name, added_at) VALUES (?1, ?2, ?3, ?4)"),
        params![attachment, record, name, now()],
    )?;
    let id = tx.last_insert_rowid();
    audit(
        &tx,
        "add_file",
        table,
        Some(record),
        None,
        Some(json!({ "file": id, "name": name })),
    )?;
    tx.commit()?;
    Ok(id)
}

pub fn list(conn: &Connection, target: Target) -> Res<Vec<RecordFile>> {
    let (_, column, record) = target.parts();
    let rows = conn
        .prepare(&format!(
            "SELECT f.id, f.file_name, a.size_bytes, f.added_at FROM record_file f
               JOIN attachment a ON a.id = f.attachment_id
              WHERE f.{column} = ?1 AND f.removed_at IS NULL ORDER BY f.id"
        ))?
        .query_map([record], |r| {
            Ok(RecordFile {
                id: r.get(0)?,
                name: r.get(1)?,
                size_bytes: r.get(2)?,
                added_at: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Takes a file off its record. The audit log and the stored file stay.
pub fn remove(conn: &mut Connection, id: i64) -> Res<()> {
    let tx = conn.transaction()?;
    let changed = tx.execute(
        "UPDATE record_file SET removed_at = ?1 WHERE id = ?2 AND removed_at IS NULL",
        params![now(), id],
    )?;
    if changed == 0 {
        return Err(rule("That file is already removed."));
    }
    audit(&tx, "remove_file", "record_file", Some(id), None, None)?;
    tx.commit()?;
    Ok(())
}

/// Name without extension, extension and bytes, for a copy to open.
pub fn read(conn: &Connection, store: &Store, id: i64) -> Res<(String, &'static str, Vec<u8>)> {
    let (attachment, name, mime): (i64, String, String) = conn
        .query_row(
            "SELECT f.attachment_id, f.file_name, a.mime FROM record_file f
               JOIN attachment a ON a.id = f.attachment_id WHERE f.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That file does not exist."))?;
    let (_, bytes) = store.read(conn, attachment)?;
    // The extension comes from the content, so a copy can only open in a
    // viewer, whatever the original was called.
    let ext = match mime.as_str() {
        "application/pdf" => "pdf",
        "image/png" => "png",
        _ => "jpg",
    };
    let stem: String = Path::new(&name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
        .take(80)
        .collect();
    let stem = stem.trim_matches(['.', ' ']);
    Ok((format!("{id}-{stem}"), ext, bytes))
}
