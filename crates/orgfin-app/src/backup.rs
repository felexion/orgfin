// SPDX-License-Identifier: GPL-3.0-or-later
//! `.orgfin` backups: a zip of the database and stored files, encrypted with
//! the organization's passphrase in the age format.
//!
//! Inside the zip: `manifest.json` with a SHA-256 for every file,
//! `database.sqlite`, and `attachments/`. The shell keeps the passphrase in
//! the operating system's credential store; this module only receives it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use age::secrecy::SecretString;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use zip::write::SimpleFileOptions;

use crate::common::{audit, internal, now, rule, AppError, Res};
use crate::render::render_plain;
use crate::settings::is_configured;
use crate::store::{check_health, sha256, write_new, Store};
use crate::text::long_date;

/// Files by their path inside the backup.
type NamedFiles = Vec<(String, Vec<u8>)>;

const FORMAT_VERSION: u32 = 1;
const DATABASE: &str = "database.sqlite";
const MANIFEST: &str = "manifest.json";
/// Automatic backups kept in the data folder.
const KEEP: usize = 10;
/// Made before a semester closes. Only this one can bring it back, so it is
/// never removed.
pub const BEFORE_CLOSING: &str = "before-closing";
/// scrypt cost, 2^18: about a second on an ordinary laptop. Fixed instead of
/// measured, so a backup made on a fast machine opens on a slow one.
const WORK_FACTOR: u8 = 18;
/// Refuse to unpack anything beyond this, whatever a file claims.
const MAX_UNPACKED: u64 = 2 * GB;
/// What a backup may hold. The rest of the limit is room for the manifest.
const MAX_BOOKS: u64 = MAX_UNPACKED - GB / 16;
const GB: u64 = 1024 * 1024 * 1024;
/// Days of work without a backup saved by hand before the Overview says so.
const REMIND_AFTER: i64 = 14;
pub const MIN_PASSPHRASE: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format_version: u32,
    pub app_version: String,
    pub schema_version: usize,
    pub organization: String,
    /// `manual`, `session-end`, `before-closing`, `before-restore` or
    /// `before-migration`.
    pub kind: String,
    pub created_at: String,
    /// Path inside the backup to SHA-256.
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub path: PathBuf,
    pub size_bytes: u64,
}

/// 24 characters from 32 that can't be misread for one another: 120 bits.
pub fn generate_passphrase() -> Res<String> {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut raw = [0u8; 24];
    getrandom::fill(&mut raw).map_err(internal)?;
    let groups: Vec<String> = raw
        .chunks(4)
        .map(|c| {
            c.iter()
                .map(|b| char::from(ALPHABET[usize::from(b & 31)]))
                .collect()
        })
        .collect();
    Ok(groups.join("-"))
}

pub fn check_passphrase(passphrase: &str) -> Res<()> {
    if passphrase != passphrase.trim() {
        return Err(rule("The passphrase can't start or end with a space."));
    }
    if passphrase.chars().count() < MIN_PASSPHRASE {
        return Err(rule(format!(
            "Use at least {MIN_PASSPHRASE} characters for the passphrase."
        )));
    }
    Ok(())
}

/// The sheet the Adviser keeps sealed.
pub fn recovery_sheet(conn: &Connection, passphrase: &str, today: &str) -> Res<Vec<u8>> {
    let org: String = conn.query_row("SELECT name FROM org", [], |r| r.get(0))?;
    render_plain(
        "recovery",
        &json!({ "org": org, "date": long_date(today), "passphrase": passphrase }),
    )
}

/// A suggested file name, such as `orgfin-SCS-20261222-0830.orgfin`.
pub fn file_name(conn: &Connection, kind: &str) -> Res<String> {
    let org: Option<String> = conn
        .query_row("SELECT short_code FROM org", [], |r| r.get(0))
        .optional()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let suffix = if kind == "manual" {
        String::new()
    } else {
        format!("-{kind}")
    };
    Ok(format!(
        "orgfin-{}-{stamp}{suffix}.orgfin",
        org.unwrap_or_else(|| "NEW".to_owned())
    ))
}

/// Checks the books, then writes an encrypted backup to `to`.
pub fn create(
    conn: &Connection,
    store: &Store,
    passphrase: &str,
    kind: &str,
    to: &Path,
) -> Res<BackupFile> {
    check_passphrase(passphrase)?;
    check_health(conn)?;
    if books_size(conn)? > MAX_BOOKS {
        return Err(rule(
            "The books and attached files are over 2 GB, which is more than a backup can hold. No backup was made. Report this from the Help page.",
        ));
    }
    let mut files: NamedFiles = vec![(DATABASE.to_owned(), snapshot(conn, store)?)];
    let ids: Vec<(i64, String)> = conn
        .prepare("SELECT id, rel_path FROM attachment ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, rel) in ids {
        files.push((rel, store.read(conn, id)?.1));
    }
    let manifest = Manifest {
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        schema_version: conn
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?
            .try_into()
            .map_err(internal)?,
        organization: conn
            .query_row("SELECT name FROM org", [], |r| r.get(0))
            .optional()?
            .unwrap_or_default(),
        kind: kind.to_owned(),
        created_at: now(),
        files: files
            .iter()
            .map(|(name, bytes)| (name.clone(), sha256(bytes)))
            .collect(),
    };
    let sealed = encrypt(&pack(&manifest, &files)?, passphrase)?;
    write_new(to, &sealed)?;
    // Read it back: a backup that can't be opened is worse than none.
    let written = fs::read(to)?;
    if written != sealed {
        return Err(internal(
            "The backup was not written correctly. Try another folder or drive.",
        ));
    }
    audit(
        conn,
        "backup",
        "backup",
        None,
        None,
        Some(json!({ "kind": kind })),
    )?;
    Ok(BackupFile {
        path: to.to_owned(),
        size_bytes: written.len() as u64,
    })
}

/// What a backup would unpack to: the database and every stored file.
fn books_size(conn: &Connection) -> Res<u64> {
    let size: i64 = conn.query_row(
        "SELECT (SELECT page_count FROM pragma_page_count) * (SELECT page_size FROM pragma_page_size)
              + (SELECT COALESCE(SUM(size_bytes), 0) FROM attachment)",
        [],
        |r| r.get(0),
    )?;
    size.try_into().map_err(internal)
}

/// What the Overview says about backups. The automatic ones stay on this
/// computer, so only those saved by hand count.
pub(crate) fn reminders(conn: &Connection, today: &str) -> Res<Vec<String>> {
    let mut out = Vec::new();
    let size = books_size(conn)?;
    if size > MAX_BOOKS / 2 {
        out.push(format!(
            "The books and attached files take up {:.1} GB. A backup holds 2 GB at most. Attach smaller scans from now on.",
            size as f64 / GB as f64
        ));
    }
    // From the last backup, or from the first thing recorded. Books with
    // nothing new since then need no other backup.
    let (last, days): (Option<String>, Option<i64>) = conn.query_row(
        "WITH saved AS (
             SELECT MAX(id) AS id FROM audit_log
              WHERE action = 'restore'
                 OR (action = 'backup' AND json_extract(after_json, '$.kind') = 'manual')),
         work AS (
             SELECT MIN(at) AS at FROM audit_log, saved
              WHERE audit_log.id > COALESCE(saved.id, 0) AND action <> 'backup')
         SELECT (SELECT date(at, 'localtime') FROM audit_log WHERE id = saved.id),
                CAST(julianday(?1) - julianday(date(work.at, 'localtime')) AS INTEGER)
           FROM saved, work",
        [today],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if days.is_some_and(|d| d >= REMIND_AFTER) {
        out.push(match last {
            Some(day) => format!(
                "The last backup you saved was on {}. Save a new one and keep it off this computer.",
                long_date(&day)
            ),
            None => "You have not saved a backup yet. Save one and keep it off this computer."
                .to_owned(),
        });
    }
    Ok(out)
}

/// A backup into the data folder's own `backups`, keeping the newest ones and
/// those made before a semester closed.
pub fn create_automatic(
    conn: &Connection,
    store: &Store,
    passphrase: &str,
    kind: &str,
) -> Res<BackupFile> {
    fs::create_dir_all(store.backups())?;
    let made = create(
        conn,
        store,
        passphrase,
        kind,
        &store.backups().join(file_name(conn, kind)?),
    )?;
    let mut old: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(store.backups())?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.ends_with(".orgfin") && !name.contains(BEFORE_CLOSING)
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    old.sort();
    let extra = old.len().saturating_sub(KEEP);
    for (_, path) in old.into_iter().take(extra) {
        if path != made.path {
            fs::remove_file(path)?;
        }
    }
    Ok(made)
}

/// A consistent copy of the live database, through SQLite's backup API.
fn snapshot(conn: &Connection, store: &Store) -> Res<Vec<u8>> {
    let path = store.dir.join("snapshot.sqlite");
    remove_database(&path)?;
    {
        let mut copy = Connection::open(&path)?;
        let run = rusqlite::backup::Backup::new(conn, &mut copy)?;
        run.run_to_completion(1000, Duration::ZERO, None)?;
        drop(run);
        // One self-contained file, with no write-ahead log beside it.
        copy.pragma_update(None, "journal_mode", "DELETE")?;
    }
    let bytes = fs::read(&path)?;
    remove_database(&path)?;
    Ok(bytes)
}

/// A database and the files SQLite may keep beside it. They move together: a
/// leftover log would be replayed into whatever database took its place. The
/// database comes first, so a crash halfway never leaves it without its log.
fn database_files(path: &Path) -> [PathBuf; 4] {
    ["", "-wal", "-shm", "-journal"].map(|suffix| {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        p.into()
    })
}

fn move_database(from: &Path, to: &Path) -> Res<()> {
    for (a, b) in database_files(from).iter().zip(database_files(to)) {
        if a.exists() {
            fs::rename(a, b)?;
        }
    }
    Ok(())
}

/// Puts back what `move_database` moved, even if it stopped halfway. The
/// database comes last, so this can stop halfway too and be run again.
fn put_back(from: &Path, to: &Path) -> Res<()> {
    for (a, b) in database_files(from).iter().zip(database_files(to)).rev() {
        if a.exists() {
            fs::rename(a, b)?;
        }
    }
    Ok(())
}

/// The database goes last, so no log is ever left without it.
fn remove_database(path: &Path) -> Res<()> {
    for file in database_files(path).into_iter().rev() {
        match fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

fn pack(manifest: &Manifest, files: &[(String, Vec<u8>)]) -> Res<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().large_file(true);
    zip.start_file(MANIFEST, options).map_err(internal)?;
    zip.write_all(&serde_json::to_vec_pretty(manifest)?)?;
    for (name, bytes) in files {
        zip.start_file(name.as_str(), options).map_err(internal)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish().map_err(internal)?.into_inner())
}

fn encrypt(plain: &[u8], passphrase: &str) -> Res<Vec<u8>> {
    let mut recipient = age::scrypt::Recipient::new(SecretString::from(passphrase.to_owned()));
    recipient.set_work_factor(WORK_FACTOR);
    age::encrypt(&recipient, plain).map_err(internal)
}

fn decrypt(sealed: &[u8], passphrase: &str) -> Res<Vec<u8>> {
    let mut identity = age::scrypt::Identity::new(SecretString::from(passphrase.trim().to_owned()));
    identity.set_max_work_factor(WORK_FACTOR + 2);
    age::decrypt(&identity, sealed).map_err(|e| match e {
        age::DecryptError::InvalidHeader
        | age::DecryptError::UnknownFormat
        | age::DecryptError::NoMatchingKeys => rule("This file is not an OrgFin backup."),
        age::DecryptError::Io(e) => rule(format!("The backup file is damaged or incomplete: {e}")),
        _ => rule("The backup didn't open. Check the passphrase: capital letters, digits and dashes count."),
    })
}

fn damaged(what: impl std::fmt::Display) -> AppError {
    rule(format!("The backup file is damaged: {what}."))
}

/// Unpacks and verifies a decrypted backup. Only names that OrgFin itself
/// writes are accepted, so a crafted file can't place anything elsewhere.
fn unpack(plain: Vec<u8>) -> Res<(Manifest, NamedFiles)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(plain)).map_err(damaged)?;
    let mut manifest: Option<Manifest> = None;
    let mut files = Vec::new();
    let mut names = BTreeSet::new();
    let mut budget = MAX_UNPACKED;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(damaged)?;
        let name = entry.name().map_err(damaged)?.into_owned();
        let mut bytes = Vec::new();
        entry.by_ref().take(budget + 1).read_to_end(&mut bytes)?;
        budget = budget
            .checked_sub(bytes.len() as u64)
            .ok_or_else(|| rule("The backup is too large to restore."))?;
        if !names.insert(name.clone()) {
            return Err(damaged(format!("{name} appears twice")));
        }
        if name == MANIFEST {
            manifest = Some(serde_json::from_slice(&bytes).map_err(damaged)?);
        } else {
            files.push((name, bytes));
        }
    }
    let manifest = manifest.ok_or_else(|| damaged("it has no manifest"))?;
    if manifest.format_version > FORMAT_VERSION
        || manifest.schema_version > orgfin_db::SCHEMA_VERSION
    {
        return Err(rule(format!(
            "This backup was made by a newer OrgFin ({}). Install that version or later, then restore.",
            manifest.app_version
        )));
    }
    if files.len() != manifest.files.len() {
        return Err(damaged("its files don't match its manifest"));
    }
    for (name, bytes) in &files {
        if name != DATABASE && !is_attachment_name(name) {
            return Err(damaged(format!("unexpected file {name}")));
        }
        if manifest.files.get(name) != Some(&sha256(bytes)) {
            return Err(damaged(format!("{name} doesn't match its checksum")));
        }
    }
    if !manifest.files.contains_key(DATABASE) {
        return Err(damaged("it has no database"));
    }
    Ok((manifest, files))
}

/// `attachments/<64 hex digits>.<pdf|png|jpg|webp>`
fn is_attachment_name(name: &str) -> bool {
    let Some((stem, ext)) = name
        .strip_prefix("attachments/")
        .and_then(|n| n.split_once('.'))
    else {
        return false;
    };
    stem.len() == 64
        && stem
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && ["pdf", "png", "jpg", "webp"].contains(&ext)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub organization: String,
    pub created_at: String,
    /// Backup of what was replaced, if there was anything.
    pub safety_backup: Option<PathBuf>,
}

/// Replaces the current books with a backup. The file is decrypted, verified
/// and migrated in a staging folder first, and the current books are backed up
/// before anything is touched. If the swap fails, the current books stay.
///
/// `conn` is taken out while files are swapped and is set again on return.
pub fn restore(
    conn: &mut Option<Connection>,
    store: &Store,
    file: &Path,
    passphrase: &str,
    current_passphrase: Option<&str>,
) -> Res<Restored> {
    let (manifest, files) = unpack(decrypt(&fs::read(file)?, passphrase)?)?;

    let staging = Store::new(store.dir.join("restore-staging"));
    if staging.dir.exists() {
        fs::remove_dir_all(&staging.dir)?;
    }
    fs::create_dir_all(staging.attachments())?;
    for (name, bytes) in &files {
        let to = if name == DATABASE {
            staging.database()
        } else {
            staging.dir.join(name)
        };
        write_new(&to, bytes)?;
    }
    {
        let staged = staging.open()?;
        let ids: Vec<i64> = staged
            .prepare("SELECT id FROM attachment")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for id in ids {
            staging.read(&staged, id)?;
        }
        staged.close().map_err(|(_, e)| AppError::from(e))?;
    }

    let mut safety_backup = None;
    if let Some(live) = conn.as_ref() {
        if is_configured(live)? {
            let pass = current_passphrase.unwrap_or(passphrase.trim());
            safety_backup = Some(create_automatic(live, store, pass, "before-restore")?.path);
        }
    }

    // Books that could not be opened can't be backed up, so the files are kept.
    if conn.is_none() && store.database().exists() {
        fs::create_dir_all(store.backups())?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let kept = store.backups().join(format!("damaged-{stamp}.sqlite"));
        for (from, to) in database_files(&store.database())
            .iter()
            .zip(database_files(&kept))
        {
            if from.exists() {
                fs::copy(from, to)?;
            }
        }
        safety_backup = Some(kept);
    }

    if let Some(live) = conn.take() {
        if let Err((live, e)) = live.close() {
            *conn = Some(live);
            return Err(e.into());
        }
    }
    let result = swap(store, &staging);
    match result {
        Ok(new) => {
            *conn = Some(new);
            fs::remove_dir_all(&staging.dir).ok();
            if let Some(c) = conn.as_ref() {
                audit(
                    c,
                    "restore",
                    "backup",
                    None,
                    None,
                    Some(json!({ "from": manifest.created_at })),
                )?;
            }
            Ok(Restored {
                organization: manifest.organization,
                created_at: manifest.created_at,
                safety_backup,
            })
        }
        Err(e) => {
            // Never open an empty file where the books should be.
            recover(store)?;
            *conn = Some(store.open()?);
            Err(e)
        }
    }
}

/// Where the current books wait while a restore puts others in their place.
fn previous(store: &Store) -> PathBuf {
    store.dir.join("orgfin.previous.sqlite")
}

/// Finishes what a restore left undone when the computer stopped in the middle
/// of it. Without this, OrgFin would find no books and start empty ones.
fn recover(store: &Store) -> Res<()> {
    let previous = previous(store);
    if previous.exists() && !store.database().exists() {
        put_back(&previous, &store.database())?;
    }
    Ok(())
}

/// Puts the staged database and files in place. On failure the previous
/// database is moved back.
fn swap(store: &Store, staging: &Store) -> Res<Connection> {
    fs::create_dir_all(store.attachments())?;
    // Files are named by their content, so copying can't overwrite a
    // different one.
    for entry in fs::read_dir(staging.attachments())? {
        let entry = entry?;
        let to = store.attachments().join(entry.file_name());
        write_new(&to, &fs::read(entry.path())?)?;
    }
    let live = store.database();
    let previous = previous(store);
    remove_database(&previous)?;
    let had_previous = live.exists();
    if had_previous {
        move_database(&live, &previous)?;
    }
    let opened = fs::rename(staging.database(), &live)
        .map_err(AppError::from)
        .and_then(|()| store.open());
    match opened {
        Ok(conn) => {
            remove_database(&previous)?;
            Ok(conn)
        }
        Err(e) => {
            if had_previous {
                remove_database(&live)?;
                put_back(&previous, &live)?;
            }
            Err(e)
        }
    }
}

/// Opens the store, first backing up a database that an older version wrote
/// and this one is about to migrate. Without a saved passphrase the copy is a
/// plain database in the same private folder. If the update of the books fails
/// partway, they are put back as they were. Books that an interrupted restore
/// left aside come back first.
pub fn open_with_migration_backup(store: &Store, passphrase: Option<&str>) -> Res<Connection> {
    recover(store)?;
    if let Some(v) = store.schema_on_disk()? {
        if v > 0 && v < orgfin_db::SCHEMA_VERSION {
            fs::create_dir_all(store.backups())?;
            let old = Connection::open(store.database())?;
            let before = snapshot(&old, store)?;
            match passphrase {
                // Books too large for a backup still have to open.
                Some(p) if books_size(&old)? <= MAX_BOOKS => {
                    create_automatic(&old, store, p, "before-migration")?;
                }
                _ => {
                    let to = store
                        .backups()
                        .join(format!("before-migration-v{v}.sqlite"));
                    // A copy from an earlier try is the same books.
                    if !to.exists() {
                        write_new(&to, &before)?;
                    }
                }
            }
            drop(old);
            return store.open().or_else(|e| {
                remove_database(&store.database())?;
                write_new(&store.database(), &before)?;
                Err(rule(format!(
                    "This version could not update the books, so they were put back as they were. Nothing is lost. Install the version you had before, and report this: {}",
                    e.message
                )))
            });
        }
    }
    store.open()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatus {
    pub last_backup_at: Option<String>,
    pub automatic: Vec<String>,
    pub folder: PathBuf,
}

pub fn status(conn: &Connection, store: &Store) -> Res<BackupStatus> {
    let last_backup_at = conn.query_row(
        "SELECT MAX(at) FROM audit_log WHERE action = 'backup' AND json_extract(after_json, '$.kind') = 'manual'",
        [],
        |r| r.get(0),
    )?;
    let mut automatic: Vec<String> = fs::read_dir(store.backups())?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".orgfin"))
        .collect();
    automatic.sort();
    automatic.reverse();
    Ok(BackupStatus {
        last_backup_at,
        automatic,
        folder: store.backups(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passphrases_are_long_and_unambiguous() {
        let p = generate_passphrase().unwrap();
        assert_eq!(p.len(), 29);
        assert!(!p.contains(['0', 'O', '1', 'I']));
        assert_ne!(p, generate_passphrase().unwrap());
        check_passphrase(&p).unwrap();
        assert!(check_passphrase("short").is_err());
    }

    #[test]
    fn only_our_own_file_names_unpack() {
        let hash = "a".repeat(64);
        assert!(is_attachment_name(&format!("attachments/{hash}.pdf")));
        for bad in [
            format!("attachments/../{hash}.pdf"),
            format!("attachments/{hash}.exe"),
            format!("attachments/{hash}.pdf/x"),
            format!("{hash}.pdf"),
            "attachments/x.pdf".to_owned(),
            r"attachments\..\evil.pdf".to_owned(),
        ] {
            assert!(!is_attachment_name(&bad), "{bad}");
        }
    }

    #[test]
    fn a_tampered_archive_is_refused() {
        let mut manifest = Manifest {
            format_version: 1,
            app_version: "0".into(),
            schema_version: 1,
            organization: String::new(),
            kind: "manual".into(),
            created_at: now(),
            files: [(DATABASE.to_owned(), sha256(b"db"))].into(),
        };
        let ok = vec![(DATABASE.to_owned(), b"db".to_vec())];
        unpack(pack(&manifest, &ok).unwrap()).unwrap();
        let bad = vec![(DATABASE.to_owned(), b"dX".to_vec())];
        assert!(unpack(pack(&manifest, &bad).unwrap()).is_err());
        let mut extra = ok.clone();
        extra.push(("evil.txt".into(), vec![]));
        assert!(unpack(pack(&manifest, &extra).unwrap()).is_err());
        manifest.schema_version = orgfin_db::SCHEMA_VERSION + 1;
        assert!(unpack(pack(&manifest, &ok).unwrap()).is_err());
    }
}
