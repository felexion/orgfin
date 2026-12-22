// SPDX-License-Identifier: GPL-3.0-or-later
//! The username and password asked for at every launch.
//!
//! This is a screen lock. It keeps the app closed to someone who picks up the
//! laptop; it does not encrypt the database file. It lives in its own file
//! beside the database, not inside it, for two reasons: a restored backup
//! must not lock the next treasurer out with the last one's password, and
//! once the database is encrypted the key material has to be readable before
//! the database opens. `version` leaves room for that.

use std::fs;
use std::path::PathBuf;

use argon2::password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use serde::{Deserialize, Serialize};

use crate::common::{internal, now, required, rule, Res};
use crate::store::{write_new, Store};

pub const MIN_PASSWORD: usize = 8;
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LockFile {
    version: u32,
    username: String,
    /// Argon2id, in the PHC string format with its own salt.
    password_hash: String,
    changed_at: String,
}

fn path(store: &Store) -> PathBuf {
    store.dir.join("login.json")
}

fn load(store: &Store) -> Res<Option<LockFile>> {
    let bytes = match fs::read(path(store)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    // A damaged file keeps the app locked instead of open.
    let lock: LockFile = serde_json::from_slice(&bytes)
        .map_err(|e| internal(format!("The sign-in file login.json is damaged: {e}")))?;
    if lock.version != VERSION {
        return Err(internal(
            "The sign-in file was written by a newer OrgFin. Install that version.",
        ));
    }
    Ok(Some(lock))
}

pub fn is_set(store: &Store) -> Res<bool> {
    Ok(load(store)?.is_some())
}

pub fn username(store: &Store) -> Res<Option<String>> {
    Ok(load(store)?.map(|l| l.username))
}

/// Sets or replaces the sign-in. The caller has checked who is asking.
pub fn set(store: &Store, username: &str, password: &str) -> Res<()> {
    let username = required("A username", username)?;
    if password.chars().count() < MIN_PASSWORD {
        return Err(rule(format!(
            "Use at least {MIN_PASSWORD} characters for the password."
        )));
    }
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(internal)?
        .to_string();
    let lock = LockFile {
        version: VERSION,
        username,
        password_hash,
        changed_at: now(),
    };
    fs::create_dir_all(&store.dir)?;
    write_new(&path(store), &serde_json::to_vec_pretty(&lock)?)
}

/// Capital letters in the username don't matter; in the password they do.
pub fn verify(store: &Store, username: &str, password: &str) -> Res<()> {
    let lock = load(store)?.ok_or_else(|| rule("No sign-in is set up yet."))?;
    let hash = PasswordHash::new(&lock.password_hash)
        .map_err(|e| internal(format!("The sign-in file login.json is damaged: {e}")))?;
    let password_ok = Argon2::default()
        .verify_password(password.as_bytes(), &hash)
        .is_ok();
    let name_ok = username.trim().to_lowercase() == lock.username.to_lowercase();
    if password_ok && name_ok {
        Ok(())
    } else {
        Err(rule("The username or password is wrong."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_in_only_with_the_right_pair() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        assert!(!is_set(&store).unwrap());
        assert!(verify(&store, "alex", "anything").is_err());
        assert!(set(&store, "alex", "short").is_err());
        assert!(set(&store, " ", "long enough").is_err());
        set(&store, "Alex", "long enough").unwrap();
        verify(&store, " alex ", "long enough").unwrap();
        assert!(verify(&store, "alex", "Long enough").is_err());
        assert!(verify(&store, "sam", "long enough").is_err());
        let text = fs::read_to_string(path(&store)).unwrap();
        assert!(text.contains("$argon2id$") && !text.contains("long enough"));
        set(&store, "Alex", "a new password").unwrap();
        assert!(verify(&store, "alex", "long enough").is_err());
        // Damage must not open the app.
        fs::write(path(&store), "{").unwrap();
        assert!(is_set(&store).is_err());
    }
}
