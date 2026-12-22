// SPDX-License-Identifier: GPL-3.0-or-later
//! The backup passphrase, kept in the operating system's credential store
//! (Windows Credential Manager). One entry per data folder, so practice books
//! never share a passphrase with the real ones.

use orgfin_app::common::internal;
use orgfin_app::{Res, Store};

fn entry(store: &Store) -> Res<keyring::Entry> {
    let folder = store.dir.to_string_lossy();
    keyring::Entry::new("OrgFin backup passphrase", &folder).map_err(problem)
}

fn problem(e: keyring::Error) -> orgfin_app::AppError {
    internal(format!("The system's credential store can't be used: {e}"))
}

pub fn load(store: &Store) -> Res<Option<String>> {
    match entry(store)?.get_password() {
        Ok(p) => Ok(Some(p)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(problem(e)),
    }
}

pub fn save(store: &Store, passphrase: &str) -> Res<()> {
    entry(store)?.set_password(passphrase).map_err(problem)
}
