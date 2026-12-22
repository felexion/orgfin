// SPDX-License-Identifier: GPL-3.0-or-later
//! What the window may ask for. Each command hands over to one service; no
//! rule and no accounting lives here.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{MutexGuard, PoisonError};

use orgfin_app::cash::{self, IncomeInput, JournalEntry, OpeningInput, TransferInput};
use orgfin_app::common::{internal, rule};
use orgfin_app::documents::{self, InCharge, Issued};
use orgfin_app::expenses::{self, Expense, ExpenseInput, ExpenseRow};
use orgfin_app::overview::{self, Overview};
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationRow, Project, ProjectInput, Resolution, ResolutionInput,
};
use orgfin_app::settings::{self, FundInput, LocationInput, Settings, SettingsInput, SetupInput};
use orgfin_app::store::write_new;
use orgfin_app::{backup, Res, Store};
use rusqlite::Connection;
use serde::Serialize;
use tauri::ipc::Invoke;
use tauri::{AppHandle, State, Wry};
use tauri_plugin_opener::OpenerExt;

use crate::{vault, Books, Shell};

type S<'a> = State<'a, Shell>;

fn books<'a>(s: &'a S) -> MutexGuard<'a, Books> {
    // A panic mid-command rolled its transaction back, so the connection is
    // still good.
    s.books.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with<T>(s: &S, f: impl FnOnce(&mut Connection) -> Res<T>) -> Res<T> {
    let mut b = books(s);
    match b.conn.as_mut() {
        Some(c) => f(c),
        None => Err(internal(
            b.problem.as_deref().unwrap_or("The books are not open."),
        )),
    }
}

/// Folder for copies handed to the PDF viewer. Emptied at every start.
pub fn viewed(store: &Store) -> PathBuf {
    store.dir.join("viewed")
}

/// Opens a copy in the default PDF viewer, never the stored original.
fn view(app: &AppHandle, store: &Store, name: &str, pdf: &[u8]) -> Res<()> {
    let dir = viewed(store);
    fs::create_dir_all(&dir)?;
    // The viewer may still hold an earlier copy open.
    let mut path = dir.join(format!("{name}.pdf"));
    let mut n = 1;
    while write_new(&path, pdf).is_err() {
        n += 1;
        if n > 50 {
            return Err(internal("The PDF could not be written for viewing."));
        }
        path = dir.join(format!("{name} ({n}).pdf"));
    }
    open_pdf(app, &path)
}

fn open_pdf(app: &AppHandle, path: &Path) -> Res<()> {
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| {
            internal(format!(
                "No program could open {}: {e}. Install a PDF reader.",
                path.display()
            ))
        })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    version: &'static str,
    problem: Option<String>,
    configured: bool,
    has_passphrase: bool,
    folder: PathBuf,
}

#[tauri::command(async)]
fn start(s: S) -> Res<Start> {
    let b = books(&s);
    Ok(Start {
        version: env!("CARGO_PKG_VERSION"),
        problem: b.problem.clone(),
        configured: match &b.conn {
            Some(c) => settings::is_configured(c)?,
            None => false,
        },
        has_passphrase: vault::load(&s.store)?.is_some(),
        folder: s.store.dir.clone(),
    })
}

// Setup and settings

#[tauri::command(async)]
fn default_funds() -> Vec<FundInput> {
    settings::default_funds()
}

#[tauri::command(async)]
fn setup(s: S, input: SetupInput) -> Res<()> {
    with(&s, |c| settings::setup(c, &input))
}

#[tauri::command(async)]
fn get_settings(s: S) -> Res<Settings> {
    with(&s, |c| settings::settings(c))
}

#[tauri::command(async)]
fn save_settings(s: S, input: SettingsInput) -> Res<()> {
    with(&s, |c| settings::save_settings(c, &input))
}

#[tauri::command(async)]
fn add_location(s: S, input: LocationInput) -> Res<i64> {
    with(&s, |c| settings::add_location(c, &input))
}

#[tauri::command(async)]
fn add_fund(s: S, input: FundInput) -> Res<i64> {
    with(&s, |c| settings::add_fund(c, &input))
}

#[tauri::command(async)]
fn add_category(s: S, name: String) -> Res<i64> {
    with(&s, |c| settings::add_category(c, &name))
}

#[tauri::command(async)]
fn set_image(s: S, slot: String, path: Option<PathBuf>) -> Res<()> {
    with(&s, |c| {
        settings::set_image(c, &s.store, &slot, path.as_deref())
    })
}

// Cash

#[tauri::command(async)]
fn get_overview(s: S, today: String) -> Res<Overview> {
    with(&s, |c| overview::overview(c, &today))
}

#[tauri::command(async)]
fn opening_balances(s: S, input: OpeningInput) -> Res<i64> {
    with(&s, |c| cash::opening_balances(c, &input))
}

#[tauri::command(async)]
fn record_income(s: S, input: IncomeInput) -> Res<i64> {
    with(&s, |c| cash::record_income(c, &input))
}

#[tauri::command(async)]
fn transfer(s: S, input: TransferInput) -> Res<i64> {
    with(&s, |c| cash::transfer(c, &input))
}

#[tauri::command(async)]
fn reverse_entry(s: S, id: i64, date: String, reason: String, by: String) -> Res<i64> {
    with(&s, |c| cash::reverse(c, id, &date, &reason, &by))
}

#[tauri::command(async)]
fn list_journal(s: S) -> Res<Vec<JournalEntry>> {
    with(&s, |c| cash::journal(c))
}

// Resolutions, projects, allocations

#[tauri::command(async)]
fn list_resolutions(s: S) -> Res<Vec<Resolution>> {
    with(&s, |c| resolutions::list_resolutions(c))
}

#[tauri::command(async)]
fn save_resolution(s: S, input: ResolutionInput) -> Res<i64> {
    with(&s, |c| resolutions::save_resolution(c, &input))
}

#[tauri::command(async)]
fn list_projects(s: S) -> Res<Vec<Project>> {
    with(&s, |c| resolutions::list_projects(c))
}

#[tauri::command(async)]
fn create_project(s: S, input: ProjectInput) -> Res<i64> {
    with(&s, |c| resolutions::create_project(c, &input))
}

#[tauri::command(async)]
fn list_allocations(s: S) -> Res<Vec<AllocationRow>> {
    with(&s, |c| resolutions::list_allocations(c))
}

/// Returns the warnings. With `commit` false it only checks.
#[tauri::command(async)]
fn allocate(s: S, input: AllocationInput, commit: bool) -> Res<Vec<String>> {
    with(&s, |c| resolutions::allocate(c, &input, commit))
}

#[tauri::command(async)]
fn reverse_allocation(s: S, id: i64, date: String, reason: String) -> Res<i64> {
    with(&s, |c| {
        resolutions::reverse_allocation(c, id, &date, &reason)
    })
}

// Expenses and vouchers

#[tauri::command(async)]
fn list_expenses(s: S) -> Res<Vec<ExpenseRow>> {
    with(&s, |c| expenses::list_expenses(c))
}

#[tauri::command(async)]
fn get_expense(s: S, id: i64) -> Res<Expense> {
    with(&s, |c| expenses::get_expense(c, id))
}

#[tauri::command(async)]
fn save_expense(s: S, input: ExpenseInput) -> Res<i64> {
    with(&s, |c| expenses::save_expense(c, &input))
}

#[tauri::command(async)]
fn preview_dv(app: AppHandle, s: S, id: i64, date: String, in_charge: InCharge) -> Res<()> {
    let pdf = with(&s, |c| {
        documents::preview_dv(c, &s.store, id, &date, &in_charge)
    })?;
    view(&app, &s.store, "DRAFT voucher", &pdf)
}

#[tauri::command(async)]
fn issue_dv(s: S, id: i64, date: String, in_charge: InCharge) -> Res<Issued> {
    with(&s, |c| {
        documents::issue_dv(c, &s.store, id, &date, &in_charge)
    })
}

#[tauri::command(async)]
fn view_document(app: AppHandle, s: S, id: i64) -> Res<()> {
    let (number, _, pdf) = with(&s, |c| documents::document_pdf(c, &s.store, id))?;
    view(&app, &s.store, &number, &pdf)
}

#[tauri::command(async)]
fn export_document(s: S, id: i64, path: PathBuf) -> Res<()> {
    with(&s, |c| documents::export_document(c, &s.store, id, &path))
}

#[tauri::command(async)]
fn mark_signed(s: S, id: i64, date: String) -> Res<()> {
    with(&s, |c| expenses::mark_signed(c, id, &date))
}

#[tauri::command(async)]
fn withdraw(s: S, id: i64, bank_id: i64, date: String, slip_no: String) -> Res<i64> {
    with(&s, |c| expenses::withdraw(c, id, bank_id, &date, &slip_no))
}

#[tauri::command(async)]
fn release(s: S, id: i64, date: String) -> Res<i64> {
    with(&s, |c| expenses::release(c, id, &date))
}

#[tauri::command(async)]
fn cancel_expense(
    s: S,
    id: i64,
    date: String,
    reason: String,
    by: String,
    redo: bool,
) -> Res<Option<i64>> {
    with(&s, |c| expenses::cancel(c, id, &date, &reason, &by, redo))
}

// Backups

#[tauri::command(async)]
fn backup_status(s: S) -> Res<backup::BackupStatus> {
    with(&s, |c| backup::status(c, &s.store))
}

#[tauri::command(async)]
fn suggest_passphrase() -> Res<String> {
    backup::generate_passphrase()
}

/// Writes the recovery sheet first and saves the passphrase after, so there
/// is never a passphrase in use that nobody has on paper.
#[tauri::command(async)]
fn set_passphrase(
    app: AppHandle,
    s: S,
    passphrase: String,
    sheet: PathBuf,
    today: String,
) -> Res<()> {
    backup::check_passphrase(&passphrase)?;
    let pdf = with(&s, |c| backup::recovery_sheet(c, &passphrase, &today))?;
    write_new(&sheet, &pdf)?;
    vault::save(&s.store, &passphrase)?;
    // The passphrase is set either way; the sheet is where the treasurer put it.
    let _ = open_pdf(&app, &sheet);
    Ok(())
}

#[tauri::command(async)]
fn recovery_sheet(app: AppHandle, s: S, sheet: PathBuf, today: String) -> Res<()> {
    let pass = saved_passphrase(&s)?;
    let pdf = with(&s, |c| backup::recovery_sheet(c, &pass, &today))?;
    write_new(&sheet, &pdf)?;
    open_pdf(&app, &sheet)
}

fn saved_passphrase(s: &S) -> Res<String> {
    vault::load(&s.store)?.ok_or_else(|| rule("Set the backup passphrase first."))
}

#[tauri::command(async)]
fn backup_name(s: S) -> Res<String> {
    with(&s, |c| backup::file_name(c, "manual"))
}

#[tauri::command(async)]
fn create_backup(s: S, path: PathBuf) -> Res<backup::BackupFile> {
    let pass = saved_passphrase(&s)?;
    with(&s, |c| backup::create(c, &s.store, &pass, "manual", &path))
}

#[tauri::command(async)]
fn restore_backup(s: S, path: PathBuf, passphrase: String) -> Res<backup::Restored> {
    let current = vault::load(&s.store)?;
    let mut b = books(&s);
    let done = backup::restore(
        &mut b.conn,
        &s.store,
        &path,
        &passphrase,
        current.as_deref(),
    )?;
    b.problem = None;
    if current.is_none() {
        vault::save(&s.store, passphrase.trim())?;
    }
    Ok(done)
}

#[tauri::command(async)]
fn open_backup_folder(app: AppHandle, s: S) -> Res<()> {
    app.opener()
        .open_path(s.store.backups().to_string_lossy(), None::<&str>)
        .map_err(internal)
}

pub fn handler() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        start,
        default_funds,
        setup,
        get_settings,
        save_settings,
        add_location,
        add_fund,
        add_category,
        set_image,
        get_overview,
        opening_balances,
        record_income,
        transfer,
        reverse_entry,
        list_journal,
        list_resolutions,
        save_resolution,
        list_projects,
        create_project,
        list_allocations,
        allocate,
        reverse_allocation,
        list_expenses,
        get_expense,
        save_expense,
        preview_dv,
        issue_dv,
        view_document,
        export_document,
        mark_signed,
        withdraw,
        release,
        cancel_expense,
        backup_status,
        suggest_passphrase,
        set_passphrase,
        recovery_sheet,
        backup_name,
        create_backup,
        restore_backup,
        open_backup_folder,
    ]
}
