// SPDX-License-Identifier: GPL-3.0-or-later
//! The data folder: the database, attached files and automatic backups.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

use crate::common::{internal, now, rule, Res};

#[derive(Debug, Clone)]
pub struct Store {
    pub dir: PathBuf,
}

pub fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Store { dir: dir.into() }
    }

    pub fn database(&self) -> PathBuf {
        self.dir.join("orgfin.sqlite")
    }

    pub fn attachments(&self) -> PathBuf {
        self.dir.join("attachments")
    }

    pub fn backups(&self) -> PathBuf {
        self.dir.join("backups")
    }

    /// Opens the database, creating it on first run, and checks its health.
    pub fn open(&self) -> Res<Connection> {
        fs::create_dir_all(self.attachments())?;
        fs::create_dir_all(self.backups())?;
        let conn = orgfin_db::open(&self.database())?;
        check_health(&conn)?;
        Ok(conn)
    }

    /// The schema version of the database on disk, or `None` when there is
    /// no database yet. Does not migrate it.
    pub fn schema_on_disk(&self) -> Res<Option<usize>> {
        if !self.database().exists() {
            return Ok(None);
        }
        let conn = Connection::open(self.database())?;
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        Ok(Some(v as usize))
    }

    /// Writes a file into the attachments folder and records it. The same
    /// content is stored once.
    pub fn attach(&self, conn: &Connection, name: &str, mime: &str, bytes: &[u8]) -> Res<i64> {
        let hash = sha256(bytes);
        let ext = match mime {
            "application/pdf" => "pdf",
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            _ => return Err(internal(format!("unsupported attachment type {mime}"))),
        };
        let rel = format!("attachments/{hash}.{ext}");
        let path = self.dir.join(&rel);
        if fs::read(&path).map(|b| sha256(&b) != hash).unwrap_or(true) {
            fs::create_dir_all(self.attachments())?;
            write_new(&path, bytes)?;
        }
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM attachment WHERE sha256 = ?1",
                [&hash],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        conn.execute(
            "INSERT INTO attachment (sha256, file_name, mime, size_bytes, rel_path, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![hash, name, mime, bytes.len() as i64, rel, now()],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Path and bytes of an attachment, checked against its recorded hash.
    pub fn read(&self, conn: &Connection, attachment_id: i64) -> Res<(PathBuf, Vec<u8>)> {
        let (rel, hash, name): (String, String, String) = conn.query_row(
            "SELECT rel_path, sha256, file_name FROM attachment WHERE id = ?1",
            [attachment_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let path = self.dir.join(rel);
        let bytes = fs::read(&path)
            .map_err(|e| internal(format!("The stored file {name} can't be read: {e}")))?;
        if sha256(&bytes) != hash {
            return Err(internal(format!(
                "The stored file {name} was changed outside OrgFin."
            )));
        }
        Ok((path, bytes))
    }
}

/// Writes through a temporary name, so a crash never leaves half a file under
/// the real one.
pub fn write_new(path: &Path, bytes: &[u8]) -> Res<()> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)?;
    Ok(())
}

/// The checks run at startup and before every backup: SQLite's own integrity
/// check, foreign keys, and that funds and locations hold the same total.
pub fn check_health(conn: &Connection) -> Res<()> {
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" {
        return Err(internal(format!("The database is damaged: {integrity}")));
    }
    let orphans: i64 =
        conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
            r.get(0)
        })?;
    if orphans != 0 {
        return Err(internal(format!(
            "The database is damaged: {orphans} broken references."
        )));
    }
    let diff = orgfin_db::ledger::books_difference(conn)?;
    if diff != 0 {
        return Err(internal(format!(
            "The books don't balance: funds and locations differ by {}.",
            crate::text::php(diff)
        )));
    }
    Ok(())
}

/// Reads a letterhead image picked by the treasurer: PNG, JPEG or WebP, up to 5 MB.
pub fn read_image(path: &Path) -> Res<(String, &'static str, Vec<u8>)> {
    const MAX: u64 = 5 * 1024 * 1024;
    if fs::metadata(path)?.len() > MAX {
        return Err(rule("The image is larger than 5 MB."));
    }
    let bytes = fs::read(path)?;
    let mime = match imagesize::image_type(&bytes) {
        Ok(imagesize::ImageType::Png) => "image/png",
        Ok(imagesize::ImageType::Jpeg) => "image/jpeg",
        Ok(imagesize::ImageType::Webp) => "image/webp",
        _ => return Err(rule("Choose a PNG, JPEG or WebP image.")),
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_owned());
    Ok((name, mime, bytes))
}
