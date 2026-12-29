// SPDX-License-Identifier: GPL-3.0-or-later
//! What the window may ask for. Each command hands over to one service; no
//! rule and no accounting lives here.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{MutexGuard, PoisonError};
use std::time::Duration;

use base64::prelude::{Engine, BASE64_STANDARD};

use orgfin_app::booklets::{self, BookletInput, Booklets};
use orgfin_app::budgets::{budgets, ProjectBudget};
use orgfin_app::calendar::{self, Deadline, Meeting};
use orgfin_app::cash::{
    self, FundTransferInput, IncomeInput, JournalEntry, OpeningInput, TransferInput,
};
use orgfin_app::checks::{self, BankInput, CheckInput, Checks, Sheet};
use orgfin_app::clearance::{self, Scope, Standing};
use orgfin_app::common::{audit, internal, rule};
use orgfin_app::courses::{self, CourseInput, OldText};
use orgfin_app::documents::{self, InCharge, Issued, Voucher};
use orgfin_app::enrollment::{
    self, CollectInput, Collected, CorrectionInput, EarlierPayment, FeeItem, FeeSchedule,
    FoundReceipt, Member, MemberInput, Session, SessionDetail, SessionInput,
};
use orgfin_app::expenses::{self, Expense, ExpenseInput, ExpenseRow};
use orgfin_app::files::{self, RecordFile, Target};
use orgfin_app::fines::{self, EventInput, FinesPayment, FinesSheet, MarkInput};
use orgfin_app::fines_import::{self, ImportInput, Imported, Layout, Preview};
use orgfin_app::liquidation::{self, Liquidation, LiquidationDetail, PaperInput};
use orgfin_app::meeting::{self, Report};
use orgfin_app::membership::{self, FileKind};
use orgfin_app::notes::{self, NoteInput, NotePayment, NotesBook, Route};
use orgfin_app::notes_import::{self, NotesImport, NotesImported, NotesLayout, NotesPreview};
use orgfin_app::overview::{self, Overview};
use orgfin_app::packet::{self, Packet};
use orgfin_app::papers;
use orgfin_app::petty::{self, FundingInput, GiveBackInput, PettyCash, VoucherInput};
use orgfin_app::plan::{self, ItemInput, Plan};
use orgfin_app::privacy::{self, Privacy};
use orgfin_app::resolutions::{
    self, AllocationInput, AllocationRow, Project, ProjectInput, Resolution, ResolutionInput,
};
use orgfin_app::semesters::{self, CloseInput, Preparation, SemesterRow};
use orgfin_app::settings::{
    self, Appearance, FundInput, LocationInput, Officer, Settings, SettingsInput, SetupInput,
};
use orgfin_app::soc;
use orgfin_app::statements::{self, Period, Statement, Statements};
use orgfin_app::store::write_new;
use orgfin_app::turnover::{self, Handover};
use orgfin_app::{backup, lock, Res, Store};
use rusqlite::Connection;
use serde::Serialize;
use tauri::ipc::{Channel, Invoke};
use tauri::{AppHandle, Manager, State, Wry};
use tauri_plugin_opener::OpenerExt;

use crate::updates::{self, Progress, Update};
use crate::{vault, Books, Shell};

type S<'a> = State<'a, Shell>;

fn books<'a>(s: &'a S) -> MutexGuard<'a, Books> {
    // A panic mid-command rolled its transaction back, so the connection is
    // still good.
    s.books.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The books, for someone signed in. Every command that reads or changes
/// anything goes through here.
pub fn unlocked<'a>(s: &'a S) -> Res<MutexGuard<'a, Books>> {
    if s.unlocked.load(Relaxed) {
        Ok(books(s))
    } else {
        Err(rule("Sign in first."))
    }
}

pub fn with<T>(s: &S, f: impl FnOnce(&mut Connection) -> Res<T>) -> Res<T> {
    let mut b = unlocked(s)?;
    match b.conn.as_mut() {
        Some(c) => f(c),
        None => Err(internal(
            b.problem.as_deref().unwrap_or("The books are not open."),
        )),
    }
}

/// Like `with`, for what stays possible while a closed semester is shown:
/// printing, which takes a number and goes on record.
fn printing<T>(s: &S, f: impl FnOnce(&mut Connection) -> Res<T>) -> Res<T> {
    with(s, |c| semesters::printing(c, f))
}

/// Folder for copies handed to the PDF viewer. Emptied at every start and
/// when the app is locked.
pub fn viewed(store: &Store) -> PathBuf {
    store.dir.join("viewed")
}

/// Opens a copy in the default PDF viewer, never the stored original.
fn view(app: &AppHandle, store: &Store, name: &str, ext: &str, bytes: &[u8]) -> Res<()> {
    let dir = viewed(store);
    fs::create_dir_all(&dir)?;
    // The viewer may still hold an earlier copy open.
    let mut path = dir.join(format!("{name}.{ext}"));
    let mut n = 1;
    while write_new(&path, bytes).is_err() {
        n += 1;
        if n > 50 {
            return Err(internal("The file could not be written for viewing."));
        }
        path = dir.join(format!("{name} ({n}).{ext}"));
    }
    open_file(app, &path)
}

fn open_file(app: &AppHandle, path: &Path) -> Res<()> {
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| {
            internal(format!(
                "No program could open {}: {e}. Install one that can.",
                path.display()
            ))
        })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    version: &'static str,
    /// `none`: nobody has set a username and password yet.
    login: &'static str,
    /// How the window looks, also before signing in.
    appearance: Option<Appearance>,
    /// Only for someone signed in.
    open: Option<Open>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Open {
    username: String,
    problem: Option<String>,
    configured: bool,
    has_passphrase: bool,
    folder: PathBuf,
}

#[tauri::command(async)]
fn start(s: S) -> Res<Start> {
    let b = books(&s);
    let configured = match &b.conn {
        Some(c) => settings::is_configured(c)?,
        None => false,
    };
    let appearance = match &b.conn {
        Some(c) if configured => Some(settings::appearance(c)?),
        _ => None,
    };
    // A sign-in file that can't be read keeps the app locked.
    let login = match lock::is_set(&s.store) {
        Ok(false) => "none",
        _ if s.unlocked.load(Relaxed) => "open",
        _ => "locked",
    };
    let open = match login {
        "open" => Some(Open {
            username: lock::username(&s.store)?.unwrap_or_default(),
            problem: b.problem.clone(),
            configured,
            // A computer without a credential store can still open the books.
            has_passphrase: vault::load(&s.store).ok().flatten().is_some(),
            folder: s.store.dir.clone(),
        }),
        _ => None,
    };
    Ok(Start {
        version: env!("CARGO_PKG_VERSION"),
        login,
        appearance,
        open,
    })
}

/// The window has drawn its first screen, so the splash may go.
#[tauri::command(async)]
fn window_ready(s: S) {
    s.drawn.store(true, Relaxed);
}

// Sign-in

#[tauri::command(async)]
fn create_login(s: S, username: String, password: String) -> Res<()> {
    if lock::is_set(&s.store)? {
        return Err(rule("A username and password are already set."));
    }
    lock::set(&s.store, &username, &password)?;
    s.unlocked.store(true, Relaxed);
    Ok(())
}

#[tauri::command(async)]
fn sign_in(s: S, username: String, password: String) -> Res<()> {
    slow_failure(lock::verify(&s.store, &username, &password))?;
    s.unlocked.store(true, Relaxed);
    Ok(())
}

/// Guessing gets one try a second.
fn slow_failure<T>(r: Res<T>) -> Res<T> {
    if r.is_err() {
        std::thread::sleep(Duration::from_secs(1));
    }
    r
}

#[tauri::command(async)]
fn lock_app(s: S) {
    // Whoever signs in next starts with the current semester.
    if let Some(c) = &books(&s).conn {
        let _ = semesters::view(c, None);
    }
    s.unlocked.store(false, Relaxed);
    let _ = fs::remove_dir_all(viewed(&s.store));
}

/// For a forgotten password. The backup passphrase opens every backup, so
/// whoever has it can already read the books.
#[tauri::command(async)]
fn reset_login(s: S, passphrase: String, username: String, password: String) -> Res<()> {
    let saved = vault::load(&s.store)?.ok_or_else(|| {
        rule("No backup passphrase is set on this computer, so it can't be used to sign in.")
    })?;
    if passphrase.trim() != saved {
        return slow_failure(Err(rule("That is not this computer's backup passphrase.")));
    }
    lock::set(&s.store, &username, &password)?;
    s.unlocked.store(true, Relaxed);
    on_record(&s, turnover::SIGN_IN);
    Ok(())
}

/// Writes in the books that a secret changed, never the secret. The change
/// itself is made already, so nothing fails here.
fn on_record(s: &S, action: &str) {
    if let Some(c) = &mut books(s).conn {
        let _ = semesters::printing(c, |c| audit(c, action, "sign_in", None, None, None));
    }
}

#[tauri::command(async)]
fn change_login(s: S, current: String, username: String, password: String) -> Res<()> {
    drop(unlocked(&s)?);
    let now = lock::username(&s.store)?.unwrap_or_default();
    slow_failure(lock::verify(&s.store, &now, &current))
        .map_err(|_| rule("The current password is wrong."))?;
    lock::set(&s.store, &username, &password)?;
    on_record(&s, turnover::SIGN_IN);
    Ok(())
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
fn edit_location(s: S, id: i64, input: LocationInput) -> Res<()> {
    with(&s, |c| settings::edit_location(c, id, &input))
}

#[tauri::command(async)]
fn close_account(s: S, id: i64, closed: bool) -> Res<()> {
    with(&s, |c| settings::close_account(c, id, closed))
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

#[tauri::command(async)]
fn set_appearance(s: S, input: Appearance) -> Res<()> {
    with(&s, |c| settings::set_appearance(c, &input))
}

/// The organization's logo as a data URL.
#[tauri::command(async)]
fn get_logo(s: S) -> Res<Option<String>> {
    let logo = with(&s, |c| settings::logo(c, &s.store))?;
    Ok(logo.map(|(mime, bytes)| format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes))))
}

// Semesters

#[tauri::command(async)]
fn list_semesters(s: S) -> Res<Vec<SemesterRow>> {
    with(&s, |c| semesters::list(c))
}

/// Shows a closed semester, or the current one again.
#[tauri::command(async)]
fn view_semester(s: S, id: Option<i64>) -> Res<()> {
    with(&s, |c| semesters::view(c, id))
}

#[tauri::command(async)]
fn prepare_close(s: S, today: String) -> Res<Preparation> {
    with(&s, |c| semesters::prepare(c, &today))
}

/// Closing can't be undone, so nothing closes without a backup.
#[tauri::command(async)]
fn close_semester(s: S, input: CloseInput) -> Res<()> {
    let pass = saved_passphrase(&s)?;
    with(&s, |c| {
        semesters::close(c, &s.store, &input, |c| {
            backup::create_automatic(c, &s.store, &pass, backup::BEFORE_CLOSING).map(drop)
        })
    })
}

/// The turnover report as it would print now. It takes no number.
#[tauri::command(async)]
fn preview_turnover(app: AppHandle, s: S, officers: Vec<Officer>, date: String) -> Res<()> {
    let pdf = with(&s, |c| turnover::preview(c, &s.store, &officers, &date))?;
    view(&app, &s.store, "DRAFT turnover report", "pdf", &pdf)
}

#[tauri::command(async)]
fn get_handover(s: S) -> Res<Option<Handover>> {
    with(&s, |c| turnover::handover(c))
}

#[tauri::command(async)]
fn finish_turnover(s: S, date: String) -> Res<()> {
    with(&s, |c| turnover::finish(c, &date))
}

// Calendar

#[tauri::command(async)]
fn list_deadlines(s: S, today: String) -> Res<Vec<Deadline>> {
    with(&s, |c| calendar::deadlines(c, &today))
}

#[tauri::command(async)]
fn save_meeting(s: S, input: Meeting) -> Res<i64> {
    with(&s, |c| calendar::save_meeting(c, &input))
}

#[tauri::command(async)]
fn remove_meeting(s: S, id: i64) -> Res<()> {
    with(&s, |c| calendar::remove_meeting(c, id))
}

/// Returns how many deadlines the file has.
#[tauri::command(async)]
fn export_deadlines(s: S, path: PathBuf, today: String) -> Res<usize> {
    let (text, count) = with(&s, |c| calendar::ics(c, &today))?;
    write_new(&path, text.as_bytes())?;
    Ok(count)
}

// Enrollment

#[tauri::command(async)]
fn fee_schedule(s: S) -> Res<FeeSchedule> {
    with(&s, |c| enrollment::fee_schedule(c))
}

#[tauri::command(async)]
fn save_fee_schedule(s: S, items: Vec<FeeItem>) -> Res<()> {
    with(&s, |c| enrollment::save_fee_schedule(c, &items))
}

#[tauri::command(async)]
fn list_members(s: S) -> Res<Vec<Member>> {
    with(&s, |c| enrollment::list_members(c))
}

#[tauri::command(async)]
fn save_member(s: S, input: MemberInput) -> Res<i64> {
    with(&s, |c| enrollment::save_member(c, &input))
}

#[tauri::command(async)]
fn save_courses(s: S, courses: Vec<CourseInput>) -> Res<()> {
    with(&s, |c| courses::save(c, &courses))
}

/// Sets the course of many members at once.
#[tauri::command(async)]
fn set_course(s: S, members: Vec<i64>, course: i64) -> Res<usize> {
    with(&s, |c| courses::set_course(c, &members, course))
}

/// Tracks typed by hand that are not on the list.
#[tauri::command(async)]
fn old_tracks(s: S) -> Res<Vec<OldText>> {
    with(&s, |c| courses::old_texts(c))
}

#[tauri::command(async)]
fn settle_track(
    s: S,
    text: String,
    of: Option<i64>,
    course: Option<i64>,
    track: Option<i64>,
) -> Res<()> {
    with(&s, |c| courses::settle_text(c, &text, of, course, track))
}

// Members' personal information

#[tauri::command(async)]
fn get_privacy(s: S, today: String) -> Res<Privacy> {
    with(&s, |c| privacy::overview(c, &today))
}

#[tauri::command(async)]
fn check_removal(s: S, member: i64, today: String) -> Res<privacy::Standing> {
    with(&s, |c| privacy::check(c, member, &today))
}

#[tauri::command(async)]
fn export_member(s: S, member: i64, format: FileKind, path: PathBuf, today: String) -> Res<String> {
    printing(&s, |c| {
        privacy::export(c, &s.store, member, format, &today, |bytes| {
            write_new(&path, bytes)
        })
    })
}

/// Whoever is signed in is on record as the one who did it.
#[tauri::command(async)]
fn remove_member_details(s: S, member: i64, today: String) -> Res<()> {
    let by = lock::username(&s.store)?.unwrap_or_default();
    with(&s, |c| privacy::remove(c, &s.store, member, &by, &today))
}

#[tauri::command(async)]
fn issue_privacy_notice(s: S, date: String) -> Res<Issued> {
    with(&s, |c| privacy::issue_notice(c, &s.store, &date))
}

#[tauri::command(async)]
fn find_receipts(s: S) -> Res<Vec<FoundReceipt>> {
    with(&s, |c| enrollment::find_receipts(c))
}

#[tauri::command(async)]
fn list_sessions(s: S) -> Res<Vec<Session>> {
    with(&s, |c| enrollment::list_sessions(c))
}

#[tauri::command(async)]
fn get_session(s: S, id: i64) -> Res<SessionDetail> {
    with(&s, |c| enrollment::get_session(c, id))
}

#[tauri::command(async)]
fn start_session(s: S, input: SessionInput) -> Res<i64> {
    with(&s, |c| enrollment::start_session(c, &input))
}

#[tauri::command(async)]
fn pause_session(s: S, id: i64) -> Res<()> {
    with(&s, |c| enrollment::pause_session(c, id))
}

#[tauri::command(async)]
fn resume_session(s: S, id: i64) -> Res<()> {
    with(&s, |c| enrollment::resume_session(c, id))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Ended {
    session: Session,
    /// Why no backup was made, when none was.
    backup_problem: Option<String>,
}

/// A day's collections are worth a backup of their own. The session stays
/// ended when that backup fails.
#[tauri::command(async)]
fn end_session(s: S, id: i64, counted_cash: i64, pieces: Vec<(i64, i64)>) -> Res<Ended> {
    let session = with(&s, |c| {
        enrollment::end_session(c, id, counted_cash, &pieces)
    })?;
    let backup = saved_passphrase(&s).and_then(|p| {
        with(&s, |c| {
            backup::create_automatic(c, &s.store, &p, "session-end")
        })
    });
    Ok(Ended {
        session,
        backup_problem: backup.err().map(|e| e.message),
    })
}

#[tauri::command(async)]
fn collect(s: S, input: CollectInput) -> Res<Collected> {
    with(&s, |c| enrollment::collect(c, &input))
}

#[tauri::command(async)]
fn collect_earlier(s: S, input: EarlierPayment) -> Res<i64> {
    with(&s, |c| enrollment::collect_earlier(c, &input))
}

#[tauri::command(async)]
fn correct_receipt(s: S, input: CorrectionInput) -> Res<i64> {
    with(&s, |c| enrollment::correct(c, &input))
}

#[tauri::command(async)]
fn undo_receipt(s: S, id: i64, date: String, reason: String, by: String) -> Res<i64> {
    with(&s, |c| enrollment::undo(c, id, &date, &reason, &by))
}

#[tauri::command(async)]
fn void_receipt(s: S, session: Option<i64>, receipt_no: String, date: String) -> Res<()> {
    with(&s, |c| {
        enrollment::void_receipt(c, session, &receipt_no, &date)
    })
}

#[tauri::command(async)]
fn export_members(
    s: S,
    session: Option<i64>,
    format: FileKind,
    path: PathBuf,
    today: String,
) -> Res<String> {
    printing(&s, |c| {
        membership::export(c, &s.store, session, format, &today, |bytes| {
            write_new(&path, bytes)
        })
    })
}

// Events and fines

#[tauri::command(async)]
fn fines_sheet(s: S) -> Res<FinesSheet> {
    with(&s, |c| fines::sheet(c))
}

#[tauri::command(async)]
fn save_fine_event(s: S, input: EventInput) -> Res<i64> {
    with(&s, |c| fines::save_event(c, &input))
}

#[tauri::command(async)]
fn delete_fine_event(s: S, id: i64) -> Res<()> {
    with(&s, |c| fines::delete_event(c, id))
}

#[tauri::command(async)]
fn save_attendance(s: S, event: i64, marks: Vec<MarkInput>) -> Res<usize> {
    with(&s, |c| fines::save_attendance(c, event, &marks))
}

#[tauri::command(async)]
fn collect_fines(s: S, input: FinesPayment) -> Res<i64> {
    with(&s, |c| fines::collect(c, &input))
}

#[tauri::command(async)]
fn undo_fines(s: S, id: i64, date: String, reason: String, by: String) -> Res<i64> {
    with(&s, |c| fines::undo(c, id, &date, &reason, &by))
}

#[tauri::command(async)]
fn waive_fines(s: S, fines: Vec<i64>, date: String, reason: String) -> Res<()> {
    with(&s, |c| fines::waive(c, &fines, &date, &reason))
}

#[tauri::command(async)]
fn unwaive_fines(s: S, fines: Vec<i64>) -> Res<()> {
    with(&s, |c| fines::unwaive(c, &fines))
}

#[tauri::command(async)]
fn preview_fines(s: S, path: PathBuf, layout: Layout) -> Res<Preview> {
    with(&s, |c| fines_import::preview(c, &path, &layout))
}

#[tauri::command(async)]
fn import_fines(s: S, path: PathBuf, input: ImportInput) -> Res<Imported> {
    with(&s, |c| fines_import::import(c, &path, &input))
}

// Promissory notes

#[tauri::command(async)]
fn notes_book(s: S) -> Res<NotesBook> {
    with(&s, |c| notes::book(c))
}

#[tauri::command(async)]
fn set_expected_members(s: S, expected: i64) -> Res<()> {
    with(&s, |c| notes::set_expected_members(c, expected))
}

#[tauri::command(async)]
fn issue_note(s: S, input: NoteInput) -> Res<Issued> {
    with(&s, |c| notes::issue(c, &s.store, &input))
}

#[tauri::command(async)]
fn note_route(s: S, id: i64, date: String) -> Res<Vec<Route>> {
    with(&s, |c| notes::route(c, id, &date))
}

#[tauri::command(async)]
fn pay_note(s: S, input: NotePayment) -> Res<i64> {
    with(&s, |c| notes::pay(c, &input))
}

#[tauri::command(async)]
fn undo_note(s: S, id: i64, date: String, reason: String, by: String) -> Res<i64> {
    with(&s, |c| notes::undo(c, id, &date, &reason, &by))
}

#[tauri::command(async)]
fn void_note(s: S, id: i64, date: String, reason: String) -> Res<()> {
    with(&s, |c| notes::void(c, id, &date, &reason))
}

#[tauri::command(async)]
fn preview_notes(s: S, path: PathBuf, layout: NotesLayout) -> Res<NotesPreview> {
    with(&s, |c| notes_import::preview(c, &path, &layout))
}

#[tauri::command(async)]
fn import_notes(s: S, path: PathBuf, input: NotesImport) -> Res<NotesImported> {
    with(&s, |c| notes_import::import(c, &path, &input))
}

// Clearance and the Summary of Collection

#[tauri::command(async)]
fn list_standings(s: S) -> Res<Vec<Standing>> {
    with(&s, |c| clearance::list(c))
}

#[tauri::command(async)]
fn issue_clearance(s: S, member: i64, date: String, in_charge: InCharge) -> Res<Issued> {
    with(&s, |c| {
        clearance::issue(c, &s.store, member, &date, &in_charge)
    })
}

#[tauri::command(async)]
fn export_balances(
    s: S,
    scope: Scope,
    format: FileKind,
    path: PathBuf,
    today: String,
) -> Res<String> {
    with(&s, |c| {
        clearance::export(c, &s.store, scope, format, &today, |bytes| {
            write_new(&path, bytes)
        })
    })
}

#[tauri::command(async)]
fn issue_soc(s: S, session: i64, date: String, in_charge: InCharge) -> Res<Issued> {
    printing(&s, |c| soc::issue(c, &s.store, session, &date, &in_charge))
}

// Files on records

#[tauri::command(async)]
fn list_files(s: S, target: Target) -> Res<Vec<RecordFile>> {
    with(&s, |c| files::list(c, target))
}

#[tauri::command(async)]
fn add_file(s: S, target: Target, path: PathBuf) -> Res<i64> {
    with(&s, |c| files::add(c, &s.store, target, &path))
}

#[tauri::command(async)]
fn remove_file(s: S, id: i64) -> Res<()> {
    with(&s, |c| files::remove(c, id))
}

#[tauri::command(async)]
fn view_file(app: AppHandle, s: S, id: i64) -> Res<()> {
    let (name, ext, bytes) = with(&s, |c| files::read(c, &s.store, id))?;
    view(&app, &s.store, &name, ext, &bytes)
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
fn transfer_funds(s: S, input: FundTransferInput, commit: bool) -> Res<Vec<String>> {
    with(&s, |c| cash::transfer_funds(c, &input, commit))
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

/// Budget against actual, for every project of the semester.
#[tauri::command(async)]
fn list_budgets(s: S) -> Res<Vec<ProjectBudget>> {
    with(&s, |c| budgets(c, None))
}

// Development plan

#[tauri::command(async)]
fn get_plan(s: S) -> Res<Plan> {
    with(&s, |c| plan::plan(c))
}

#[tauri::command(async)]
fn save_plan_item(s: S, input: ItemInput) -> Res<i64> {
    with(&s, |c| plan::save_item(c, &input))
}

/// Returns whether the project stayed on record without a planned budget.
#[tauri::command(async)]
fn remove_plan_item(s: S, id: i64) -> Res<bool> {
    with(&s, |c| plan::remove_item(c, id))
}

#[tauri::command(async)]
fn rename_committee(s: S, from: String, to: String) -> Res<()> {
    with(&s, |c| plan::rename_committee(c, &from, &to))
}

/// Returns the warnings. With `commit` false it only checks.
#[tauri::command(async)]
fn adopt_plan(s: S, date: String, resolution: Option<i64>, commit: bool) -> Res<Vec<String>> {
    with(&s, |c| plan::adopt(c, &date, resolution, commit))
}

#[tauri::command(async)]
fn reopen_plan(s: S, date: String, reason: String) -> Res<()> {
    with(&s, |c| plan::reopen(c, &date, &reason))
}

#[tauri::command(async)]
fn preview_plan(app: AppHandle, s: S, date: String) -> Res<()> {
    let pdf = with(&s, |c| plan::preview(c, &s.store, &date))?;
    view(&app, &s.store, "DRAFT development plan", "pdf", &pdf)
}

#[tauri::command(async)]
fn issue_plan(s: S, date: String, in_charge: InCharge) -> Res<Issued> {
    printing(&s, |c| plan::issue(c, &s.store, &date, &in_charge))
}

// Audit packets

#[tauri::command(async)]
fn packet_contents(s: S, resolution: i64) -> Res<Packet> {
    with(&s, |c| packet::contents(c, resolution))
}

#[tauri::command(async)]
fn view_packet(app: AppHandle, s: S, resolution: i64, today: String) -> Res<()> {
    let (name, pdf) = with(&s, |c| packet::build(c, &s.store, resolution, &today))?;
    view(&app, &s.store, &name, "pdf", &pdf)
}

#[tauri::command(async)]
fn export_packet(s: S, resolution: i64, today: String, path: PathBuf) -> Res<()> {
    let (_, pdf) = with(&s, |c| packet::build(c, &s.store, resolution, &today))?;
    write_new(&path, &pdf)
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
    view(&app, &s.store, "DRAFT voucher", "pdf", &pdf)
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
    view(&app, &s.store, &number, "pdf", &pdf)
}

#[tauri::command(async)]
fn export_document(s: S, id: i64, path: PathBuf) -> Res<()> {
    printing(&s, |c| documents::export_document(c, &s.store, id, &path))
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
fn release(s: S, id: i64, date: String, in_charge: InCharge) -> Res<Option<Issued>> {
    with(&s, |c| {
        expenses::release(c, &s.store, id, &date, &in_charge)
    })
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

#[tauri::command(async)]
fn list_vouchers(s: S) -> Res<Vec<Voucher>> {
    with(&s, |c| documents::list_vouchers(c))
}

// Liquidation

#[tauri::command(async)]
fn list_liquidations(s: S, today: String) -> Res<Vec<Liquidation>> {
    with(&s, |c| liquidation::list(c, &today))
}

#[tauri::command(async)]
fn get_liquidation(s: S, id: i64, today: String) -> Res<LiquidationDetail> {
    with(&s, |c| liquidation::get(c, id, &today))
}

#[tauri::command(async)]
fn save_receipt(s: S, input: PaperInput) -> Res<i64> {
    with(&s, |c| liquidation::save_receipt(c, &input))
}

#[tauri::command(async)]
fn delete_receipt(s: S, expense: i64, id: i64) -> Res<()> {
    with(&s, |c| liquidation::delete_receipt(c, expense, id))
}

#[tauri::command(async)]
fn finish_receipts(
    s: S,
    id: i64,
    date: String,
    in_charge: InCharge,
    paid_back_to: Option<String>,
) -> Res<Option<Issued>> {
    with(&s, |c| {
        liquidation::finish_receipts(c, &s.store, id, &date, &in_charge, &paid_back_to)
    })
}

#[tauri::command(async)]
fn issue_report(s: S, id: i64, date: String, in_charge: InCharge) -> Res<Issued> {
    with(&s, |c| {
        liquidation::issue_report(c, &s.store, id, &date, &in_charge)
    })
}

#[tauri::command(async)]
fn adopt_report(s: S, id: i64, adopted_on: String, today: String) -> Res<()> {
    with(&s, |c| {
        liquidation::adopt_report(c, id, &adopted_on, &today)
    })
}

#[tauri::command(async)]
fn reopen_receipts(s: S, id: i64, date: String, reason: String, by: String) -> Res<()> {
    with(&s, |c| liquidation::reopen(c, id, &date, &reason, &by))
}

#[tauri::command(async)]
fn issue_ar(s: S, receipt: i64, vendor: String, date: String) -> Res<Issued> {
    with(&s, |c| {
        papers::issue_ar(c, &s.store, receipt, &vendor, &date)
    })
}

#[tauri::command(async)]
fn void_ar(s: S, receipt: i64, date: String, reason: String) -> Res<()> {
    with(&s, |c| papers::void_ar(c, receipt, &date, &reason))
}

// Petty cash

#[tauri::command(async)]
fn get_petty_cash(s: S) -> Res<PettyCash> {
    with(&s, |c| petty::petty_cash(c))
}

#[tauri::command(async)]
fn fund_petty_cash(s: S, input: FundingInput) -> Res<i64> {
    with(&s, |c| petty::fund(c, &input))
}

#[tauri::command(async)]
fn give_back_petty_cash(s: S, input: GiveBackInput) -> Res<i64> {
    with(&s, |c| petty::give_back(c, &input))
}

#[tauri::command(async)]
fn undo_petty_cash(s: S, id: i64, date: String, reason: String, by: String) -> Res<()> {
    with(&s, |c| petty::undo_funding(c, id, &date, &reason, &by))
}

#[tauri::command(async)]
fn set_petty_cash_reminder(s: S, low: Option<i64>) -> Res<()> {
    with(&s, |c| petty::set_low(c, low))
}

#[tauri::command(async)]
fn issue_pcv(s: S, input: VoucherInput, in_charge: InCharge) -> Res<Issued> {
    with(&s, |c| {
        petty::issue_voucher(c, &s.store, &input, &in_charge)
    })
}

#[tauri::command(async)]
fn void_pcv(s: S, id: i64, date: String, reason: String, by: String) -> Res<()> {
    with(&s, |c| petty::void_voucher(c, id, &date, &reason, &by))
}

// Cash counts, passbook checks and receipt booklets

#[tauri::command(async)]
fn list_checks(s: S) -> Res<Checks> {
    with(&s, |c| checks::checks(c))
}

#[tauri::command(async)]
fn check_sheet(s: S, location: i64, date: String) -> Res<Sheet> {
    with(&s, |c| checks::sheet(c, location, &date))
}

#[tauri::command(async)]
fn save_check(s: S, input: CheckInput) -> Res<i64> {
    with(&s, |c| checks::save(c, &input))
}

#[tauri::command(async)]
fn remove_check(s: S, id: i64) -> Res<()> {
    with(&s, |c| checks::remove(c, id))
}

#[tauri::command(async)]
fn record_bank(s: S, input: BankInput) -> Res<i64> {
    with(&s, |c| checks::record_bank(c, &input))
}

#[tauri::command(async)]
fn list_booklets(s: S) -> Res<Booklets> {
    with(&s, |c| booklets::booklets(c))
}

#[tauri::command(async)]
fn save_booklet(s: S, input: BookletInput) -> Res<i64> {
    with(&s, |c| booklets::save(c, &input))
}

#[tauri::command(async)]
fn put_away_booklet(s: S, id: i64, on: Option<String>) -> Res<()> {
    with(&s, |c| booklets::put_away(c, id, on.as_deref()))
}

#[tauri::command(async)]
fn remove_booklet(s: S, id: i64) -> Res<()> {
    with(&s, |c| booklets::remove(c, id))
}

// Statements

#[tauri::command(async)]
fn list_statements(s: S, today: String) -> Res<Statements> {
    with(&s, |c| statements::statements(c, &today))
}

#[tauri::command(async)]
fn get_statement(s: S, from: String, to: String) -> Res<Statement> {
    with(&s, |c| statements::statement(c, &from, &to))
}

#[tauri::command(async)]
fn issue_statement(
    s: S,
    kind: String,
    from: String,
    to: String,
    date: String,
    in_charge: InCharge,
) -> Res<Issued> {
    printing(&s, |c| {
        statements::issue(c, &s.store, &kind, (&from, &to), &date, &in_charge)
    })
}

/// The days since the last report for a meeting.
#[tauri::command(async)]
fn meeting_period(s: S, today: String) -> Res<Period> {
    with(&s, |c| meeting::since(c, &today))
}

#[tauri::command(async)]
fn get_meeting_report(s: S, from: String, to: String, today: String) -> Res<Report> {
    with(&s, |c| meeting::report(c, &from, &to, &today))
}

#[tauri::command(async)]
fn issue_meeting_report(
    s: S,
    meeting: String,
    from: String,
    to: String,
    date: String,
    today: String,
    in_charge: InCharge,
) -> Res<Issued> {
    printing(&s, |c| {
        let days = (from.as_str(), to.as_str());
        meeting::issue(c, &s.store, &meeting, days, &date, &today, &in_charge)
    })
}

// Updates

// The only commands that use the internet. The first asks GitHub for the newest
// version after signing in, unless that is turned off on the Help page. The
// second runs only when someone clicks.

#[tauri::command(async)]
fn check_updates(app: AppHandle, s: S) -> Res<Update> {
    drop(unlocked(&s)?);
    updates::check(&app)
}

#[tauri::command]
async fn install_update(app: AppHandle, version: String, progress: Channel<Progress>) -> Res<()> {
    updates::install(app, version, progress).await
}

/// Opens one of the project's own pages in the browser, and no other address.
#[tauri::command(async)]
fn open_web(app: AppHandle, url: String) -> Res<()> {
    if !updates::PAGES.iter().any(|p| url.starts_with(p)) {
        return Err(rule("OrgFin opens only its own pages."));
    }
    app.opener().open_url(url, None::<&str>).map_err(internal)
}

/// The licenses installed with the app, by the name the window uses.
const LICENSES: [(&str, &str); 4] = [
    ("orgfin", "OrgFin-GPL-3.0.txt"),
    ("arimo", "Arimo-OFL.txt"),
    ("geist", "Geist-OFL.txt"),
    ("packages", "third-party.txt"),
];

/// The text of one license. It needs no sign-in: nothing of the books is in it.
#[tauri::command(async)]
fn read_license(app: AppHandle, name: String) -> Res<String> {
    let (_, file) = LICENSES
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| rule("There is no such license."))?;
    let dir = app.path().resource_dir().map_err(internal)?;
    fs::read_to_string(dir.join("licenses").join(file)).map_err(|e| {
        internal(format!(
            "The license file {file} is missing from the installation: {e}"
        ))
    })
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
    on_record(&s, turnover::PASSPHRASE);
    // The passphrase is set either way; the sheet is where the treasurer put it.
    let _ = open_file(&app, &sheet);
    Ok(())
}

#[tauri::command(async)]
fn recovery_sheet(app: AppHandle, s: S, sheet: PathBuf, today: String) -> Res<()> {
    let pass = saved_passphrase(&s)?;
    let pdf = with(&s, |c| backup::recovery_sheet(c, &pass, &today))?;
    write_new(&sheet, &pdf)?;
    open_file(&app, &sheet)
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
    printing(&s, |c| backup::create(c, &s.store, &pass, "manual", &path))
}

#[tauri::command(async)]
fn restore_backup(s: S, path: PathBuf, passphrase: String) -> Res<backup::Restored> {
    let current = vault::load(&s.store)?;
    let mut b = unlocked(&s)?;
    if let Some(c) = &b.conn {
        semesters::view(c, None)?;
    }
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
    drop(unlocked(&s)?);
    app.opener()
        .open_path(s.store.backups().to_string_lossy(), None::<&str>)
        .map_err(internal)
}

pub fn handler() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        start,
        window_ready,
        create_login,
        sign_in,
        lock_app,
        reset_login,
        change_login,
        default_funds,
        setup,
        get_settings,
        save_settings,
        add_location,
        edit_location,
        close_account,
        add_fund,
        add_category,
        set_image,
        set_appearance,
        get_logo,
        list_semesters,
        view_semester,
        prepare_close,
        close_semester,
        preview_turnover,
        get_handover,
        finish_turnover,
        list_deadlines,
        save_meeting,
        remove_meeting,
        export_deadlines,
        fee_schedule,
        save_fee_schedule,
        list_members,
        save_member,
        save_courses,
        set_course,
        old_tracks,
        settle_track,
        get_privacy,
        check_removal,
        export_member,
        remove_member_details,
        issue_privacy_notice,
        find_receipts,
        list_sessions,
        get_session,
        start_session,
        pause_session,
        resume_session,
        end_session,
        collect,
        collect_earlier,
        correct_receipt,
        undo_receipt,
        void_receipt,
        export_members,
        fines_sheet,
        save_fine_event,
        delete_fine_event,
        save_attendance,
        collect_fines,
        undo_fines,
        waive_fines,
        unwaive_fines,
        preview_fines,
        import_fines,
        notes_book,
        set_expected_members,
        issue_note,
        note_route,
        pay_note,
        undo_note,
        void_note,
        preview_notes,
        import_notes,
        list_standings,
        issue_clearance,
        export_balances,
        issue_soc,
        list_files,
        add_file,
        remove_file,
        view_file,
        get_overview,
        opening_balances,
        record_income,
        transfer,
        transfer_funds,
        reverse_entry,
        list_journal,
        list_resolutions,
        save_resolution,
        list_projects,
        create_project,
        list_budgets,
        get_plan,
        save_plan_item,
        remove_plan_item,
        rename_committee,
        adopt_plan,
        reopen_plan,
        preview_plan,
        issue_plan,
        packet_contents,
        view_packet,
        export_packet,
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
        list_vouchers,
        list_liquidations,
        get_liquidation,
        save_receipt,
        delete_receipt,
        finish_receipts,
        issue_report,
        adopt_report,
        reopen_receipts,
        issue_ar,
        void_ar,
        get_petty_cash,
        fund_petty_cash,
        give_back_petty_cash,
        undo_petty_cash,
        set_petty_cash_reminder,
        issue_pcv,
        void_pcv,
        list_checks,
        check_sheet,
        save_check,
        remove_check,
        record_bank,
        list_booklets,
        save_booklet,
        put_away_booklet,
        remove_booklet,
        list_statements,
        get_statement,
        issue_statement,
        meeting_period,
        get_meeting_report,
        issue_meeting_report,
        check_updates,
        install_update,
        open_web,
        read_license,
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
