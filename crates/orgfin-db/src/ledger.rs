// SPDX-License-Identifier: GPL-3.0-or-later
//! The ledger guard.
//!
//! [`post_entry`] writes one journal entry with its payments and lines inside
//! the caller's transaction, and refuses it unless every invariant holds:
//!
//! * the entry has lines, each line has a fund or a location, no zero amounts;
//! * the sum of fund lines equals the sum of location lines;
//! * the semester is open, and fund lines belong to it (semester close and
//!   turnover may also touch the next semester's funds);
//! * money leaving a restricted fund needs a resolution that authorizes it;
//! * each payment equals the sum of its lines, and payments sum to the cash in;
//! * afterwards, no touched fund and no touched location is below zero;
//! * no touched location is closed;
//! * routing: for every kind with source records (payments, releases, cash
//!   returns, withdrawals, category income, closes) the lines are
//!   re-derived from those records (see [`crate::derive`]) and must match
//!   exactly. A balanced entry posted to the wrong funds is refused.
//!
//! A reversal (storno) carries no lines: it names the entry, a reason and who
//! recorded it, and the database writes the exact mirror (see migration
//! triggers `journal_entry_reversal_*`).
//!
//! `post_entry` is crate-private. The app posts through the intents in
//! [`crate::postings`], which never take journal lines from the caller.
//!
//! A refused entry is rolled back to a savepoint; nothing of it remains.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use rusqlite::{params, OptionalExtension, Transaction};

use crate::derive::{self, Derived};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    OpeningBalance,
    Income,
    Disbursement,
    CashReturn,
    LocationTransfer,
    FundTransfer,
    BankAdjustment,
    PettyCashSpend,
    SemesterClose,
    Turnover,
    Reversal,
}

impl EntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EntryKind::OpeningBalance => "opening_balance",
            EntryKind::Income => "income",
            EntryKind::Disbursement => "disbursement",
            EntryKind::CashReturn => "cash_return",
            EntryKind::LocationTransfer => "location_transfer",
            EntryKind::FundTransfer => "fund_transfer",
            EntryKind::BankAdjustment => "bank_adjustment",
            EntryKind::PettyCashSpend => "petty_cash_spend",
            EntryKind::SemesterClose => "semester_close",
            EntryKind::Turnover => "turnover",
            EntryKind::Reversal => "reversal",
        }
    }

    fn crosses_semesters(self) -> bool {
        matches!(self, EntryKind::SemesterClose | EntryKind::Turnover)
    }

    /// Kinds that move restricted money without a resolution: rolling balances
    /// forward, and undoing an entry that was itself checked.
    fn exempt_from_restriction(self) -> bool {
        matches!(
            self,
            EntryKind::SemesterClose | EntryKind::Turnover | EntryKind::Reversal
        )
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct NewLine {
    pub fund_id: Option<i64>,
    pub location_id: Option<i64>,
    pub amount: i64,
    /// Index into [`NewEntry::payments`].
    pub payment: Option<usize>,
    pub fee_part_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct NewPayment {
    pub amount: i64,
    pub enrollment_id: Option<i64>,
    pub promissory_note_id: Option<i64>,
    pub fine_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct NewEntry {
    pub semester_id: i64,
    pub kind: EntryKind,
    pub entry_date: String,
    pub memo: Option<String>,
    pub reference: Option<String>,
    pub resolution_id: Option<i64>,
    pub expense_id: Option<i64>,
    pub document_id: Option<i64>,
    pub reverses_entry_id: Option<i64>,
    /// Required on a reversal: why, and who recorded it.
    pub reason: Option<String>,
    pub recorded_by: Option<String>,
    /// A correction: the reversed entry this one is posted in place of.
    pub replaces_entry_id: Option<i64>,
    pub income_category_id: Option<i64>,
    pub payments: Vec<NewPayment>,
    pub lines: Vec<NewLine>,
}

impl NewEntry {
    pub(crate) fn new(semester_id: i64, kind: EntryKind, entry_date: &str) -> Self {
        NewEntry {
            semester_id,
            kind,
            entry_date: entry_date.to_owned(),
            memo: None,
            reference: None,
            resolution_id: None,
            expense_id: None,
            document_id: None,
            reverses_entry_id: None,
            reason: None,
            recorded_by: None,
            replaces_entry_id: None,
            income_category_id: None,
            payments: Vec::new(),
            lines: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn line(
        mut self,
        fund_id: Option<i64>,
        location_id: Option<i64>,
        amount: i64,
    ) -> Self {
        self.lines.push(NewLine {
            fund_id,
            location_id,
            amount,
            ..Default::default()
        });
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    NoLines,
    LineWithoutFundOrLocation {
        line: usize,
    },
    ZeroAmount {
        line: usize,
    },
    Unbalanced {
        fund_total: i64,
        location_total: i64,
    },
    SemesterNotOpen {
        semester_id: i64,
    },
    FundOutsideSemester {
        fund_id: i64,
    },
    RestrictedFundNeedsResolution {
        fund_id: i64,
        fund: String,
    },
    PaymentIndexOutOfRange {
        line: usize,
    },
    PaymentMismatch {
        payment: usize,
        payment_amount: i64,
        lines_total: i64,
    },
    PaymentsDontMatchCash {
        payments_total: i64,
        location_total: i64,
    },
    FundShort {
        fund_id: i64,
        fund: String,
        balance: i64,
    },
    LocationShort {
        location_id: i64,
        location: String,
        balance: i64,
    },
    /// A domain rule refused the event (overpayment, unsigned DV, ...).
    Rule(String),
    /// A closed bank account takes no entries, not even one that undoes an
    /// older one.
    LocationClosed {
        location: String,
    },
    /// The entry balances but its lines are not what the source records
    /// require.
    Misrouted {
        expected: String,
        got: String,
    },
    Sqlite(String),
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use LedgerError::*;
        match self {
            NoLines => write!(f, "an entry needs at least one line"),
            LineWithoutFundOrLocation { line } => write!(f, "line {line} has neither a fund nor a location"),
            ZeroAmount { line } => write!(f, "line {line} has a zero amount"),
            Unbalanced { fund_total, location_total } => write!(
                f,
                "entry does not balance: funds {fund_total} vs locations {location_total} (centavos)"
            ),
            SemesterNotOpen { semester_id } => write!(f, "semester {semester_id} is not open"),
            FundOutsideSemester { fund_id } => write!(f, "fund {fund_id} belongs to another semester"),
            RestrictedFundNeedsResolution { fund, .. } => {
                write!(f, "{fund} is restricted: a resolution authorizing its use is required")
            }
            PaymentIndexOutOfRange { line } => write!(f, "line {line} points at a payment that does not exist"),
            PaymentMismatch { payment, payment_amount, lines_total } => write!(
                f,
                "payment {payment} is {payment_amount} but its lines sum to {lines_total} (centavos)"
            ),
            PaymentsDontMatchCash { payments_total, location_total } => write!(
                f,
                "payments total {payments_total} but cash received is {location_total} (centavos)"
            ),
            FundShort { fund, balance, .. } => {
                write!(f, "{fund} would fall below zero (balance after: {balance} centavos)")
            }
            LocationShort { location, balance, .. } => {
                write!(f, "{location} would fall below zero (balance after: {balance} centavos)")
            }
            LocationClosed { location } => {
                write!(f, "{location} is closed. Reopen it in Settings first.")
            }
            Rule(msg) => write!(f, "{msg}"),
            Misrouted { expected, got } => write!(
                f,
                "entry is misrouted: expected lines {expected}, got {got}"
            ),
            Sqlite(msg) => write!(f, "database error: {msg}"),
        }
    }
}

impl std::error::Error for LedgerError {}

impl From<rusqlite::Error> for LedgerError {
    fn from(e: rusqlite::Error) -> Self {
        LedgerError::Sqlite(e.to_string())
    }
}

/// Validates and writes one entry. Returns the new entry id. Runs inside a
/// savepoint, so a refused entry leaves nothing behind even if the caller
/// goes on using the transaction.
pub(crate) fn post_entry(
    tx: &Transaction,
    entry: &NewEntry,
    now: &str,
) -> Result<i64, LedgerError> {
    tx.execute_batch("SAVEPOINT post_entry")?;
    match post_entry_inner(tx, entry, now) {
        Ok(id) => {
            tx.execute_batch("RELEASE post_entry")?;
            Ok(id)
        }
        Err(e) => {
            tx.execute_batch("ROLLBACK TO post_entry; RELEASE post_entry")?;
            Err(e)
        }
    }
}

fn post_entry_inner(tx: &Transaction, entry: &NewEntry, now: &str) -> Result<i64, LedgerError> {
    if entry.kind == EntryKind::Reversal {
        check_reversal(tx, entry)?;
    } else {
        check_shape(entry)?;
    }

    let status: Option<String> = tx
        .query_row(
            "SELECT status FROM semester WHERE id = ?1",
            [entry.semester_id],
            |r| r.get(0),
        )
        .optional()?;
    if status.as_deref() != Some("open") {
        return Err(LedgerError::SemesterNotOpen {
            semester_id: entry.semester_id,
        });
    }

    let funds: BTreeSet<i64> = entry.lines.iter().filter_map(|l| l.fund_id).collect();
    for &fund_id in &funds {
        let (semester_id, sem_status, restricted, name): (i64, String, bool, String) = tx
            .query_row(
                "SELECT f.semester_id, s.status, f.restricted, f.name
               FROM fund f JOIN semester s ON s.id = f.semester_id WHERE f.id = ?1",
                [fund_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
        let same_semester = semester_id == entry.semester_id;
        if !same_semester && !(entry.kind.crosses_semesters() && sem_status != "closed") {
            return Err(LedgerError::FundOutsideSemester { fund_id });
        }
        let outflow = entry
            .lines
            .iter()
            .filter(|l| l.fund_id == Some(fund_id))
            .map(|l| l.amount)
            .sum::<i64>()
            < 0;
        if restricted && outflow && !entry.kind.exempt_from_restriction() {
            let authorized = match entry.resolution_id {
                Some(res) => tx
                    .query_row(
                        "SELECT 1 FROM resolution_authorized_fund WHERE resolution_id = ?1 AND fund_id = ?2",
                        params![res, fund_id],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some(),
                None => false,
            };
            if !authorized {
                return Err(LedgerError::RestrictedFundNeedsResolution {
                    fund_id,
                    fund: name,
                });
            }
        }
    }

    check_routing(tx, entry)?;

    tx.execute(
        "INSERT INTO journal_entry (semester_id, kind, entry_date, memo, reference, resolution_id,
             expense_id, document_id, reverses_entry_id, income_category_id, created_at,
             reason, recorded_by, replaces_entry_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            entry.semester_id,
            entry.kind.as_str(),
            entry.entry_date,
            entry.memo,
            entry.reference,
            entry.resolution_id,
            entry.expense_id,
            entry.document_id,
            entry.reverses_entry_id,
            entry.income_category_id,
            now,
            entry.reason,
            entry.recorded_by,
            entry.replaces_entry_id,
        ],
    )?;
    let entry_id = tx.last_insert_rowid();

    let mut payment_ids = Vec::with_capacity(entry.payments.len());
    for p in &entry.payments {
        tx.execute(
            "INSERT INTO payment (entry_id, amount, enrollment_id, promissory_note_id, fine_id)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                entry_id,
                p.amount,
                p.enrollment_id,
                p.promissory_note_id,
                p.fine_id
            ],
        )?;
        payment_ids.push(tx.last_insert_rowid());
    }

    {
        let mut stmt = tx.prepare(
            "INSERT INTO journal_line (entry_id, fund_id, location_id, amount, payment_id, fee_part_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for l in &entry.lines {
            let payment_id = l.payment.map(|i| payment_ids[i]);
            stmt.execute(params![
                entry_id,
                l.fund_id,
                l.location_id,
                l.amount,
                payment_id,
                l.fee_part_id
            ])?;
        }
    }

    // Balance checks read what was written: a reversal's lines are generated
    // by the database.
    let funds: BTreeSet<i64> = written(tx, entry_id, "fund_id")?;
    for &fund_id in &funds {
        let (balance, name): (i64, String) = tx.query_row(
            "SELECT balance, name FROM fund_balance WHERE fund_id = ?1",
            [fund_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if balance < 0 {
            return Err(LedgerError::FundShort {
                fund_id,
                fund: name,
                balance,
            });
        }
    }
    let locations: BTreeSet<i64> = written(tx, entry_id, "location_id")?;
    for &location_id in &locations {
        let (balance, name, active): (i64, String, bool) = tx.query_row(
            "SELECT b.balance, b.name, l.active
               FROM location_balance b JOIN location l ON l.id = b.location_id WHERE l.id = ?1",
            [location_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if !active {
            return Err(LedgerError::LocationClosed { location: name });
        }
        if balance < 0 {
            return Err(LedgerError::LocationShort {
                location_id,
                location: name,
                balance,
            });
        }
    }

    check_after(tx, entry)?;

    Ok(entry_id)
}

fn written(tx: &Transaction, entry_id: i64, column: &str) -> Result<BTreeSet<i64>, LedgerError> {
    let mut stmt = tx.prepare(&format!(
        "SELECT DISTINCT {column} FROM journal_line WHERE entry_id = ?1 AND {column} IS NOT NULL"
    ))?;
    let rows = stmt.query_map([entry_id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// A storno: names an ordinary entry not yet reversed, gives a reason and
/// who recorded it, and carries no lines or payments of its own. The
/// database writes the exact mirror.
fn check_reversal(tx: &Transaction, e: &NewEntry) -> Result<(), LedgerError> {
    if !e.lines.is_empty() || !e.payments.is_empty() {
        return Err(rule(
            "a reversal's lines are generated by the database; pass none",
        ));
    }
    let blank = |v: &Option<String>| v.as_deref().is_none_or(|s| s.trim().is_empty());
    if blank(&e.reason) || blank(&e.recorded_by) {
        return Err(rule("a reversal needs a reason and who recorded it"));
    }
    let orig = e
        .reverses_entry_id
        .ok_or_else(|| rule("a reversal names the entry it reverses"))?;
    let kind: String = tx
        .query_row(
            "SELECT kind FROM journal_entry WHERE id = ?1",
            [orig],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rule(format!("entry {orig} does not exist")))?;
    if kind == "reversal" {
        return Err(rule(
            "a reversal cannot itself be reversed; post the entry again",
        ));
    }
    if kind == "semester_close" || kind == "turnover" {
        return Err(rule("the end of a semester cannot be reversed"));
    }
    let reversed: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM journal_entry WHERE reverses_entry_id = ?1)",
        [orig],
        |r| r.get(0),
    )?;
    if reversed {
        return Err(rule(format!("entry {orig} is already reversed")));
    }
    Ok(())
}

fn check_shape(entry: &NewEntry) -> Result<(), LedgerError> {
    if entry.lines.is_empty() {
        return Err(LedgerError::NoLines);
    }
    let mut fund_total = 0i64;
    let mut location_total = 0i64;
    let mut per_payment: BTreeMap<usize, i64> = BTreeMap::new();
    for (i, l) in entry.lines.iter().enumerate() {
        if l.fund_id.is_none() && l.location_id.is_none() {
            return Err(LedgerError::LineWithoutFundOrLocation { line: i });
        }
        if l.amount == 0 {
            return Err(LedgerError::ZeroAmount { line: i });
        }
        if l.fund_id.is_some() {
            fund_total += l.amount;
        }
        if l.location_id.is_some() {
            location_total += l.amount;
        }
        if let Some(p) = l.payment {
            if p >= entry.payments.len() {
                return Err(LedgerError::PaymentIndexOutOfRange { line: i });
            }
            *per_payment.entry(p).or_default() += l.amount;
        }
    }
    if fund_total != location_total {
        return Err(LedgerError::Unbalanced {
            fund_total,
            location_total,
        });
    }
    if !entry.payments.is_empty() {
        for (i, p) in entry.payments.iter().enumerate() {
            let lines_total = per_payment.get(&i).copied().unwrap_or(0);
            if lines_total != p.amount {
                return Err(LedgerError::PaymentMismatch {
                    payment: i,
                    payment_amount: p.amount,
                    lines_total,
                });
            }
        }
        let payments_total: i64 = entry.payments.iter().map(|p| p.amount).sum();
        if payments_total != location_total {
            return Err(LedgerError::PaymentsDontMatchCash {
                payments_total,
                location_total,
            });
        }
    }
    Ok(())
}

fn as_derived(l: &NewLine) -> Derived {
    Derived {
        fund_id: l.fund_id,
        location_id: l.location_id,
        fee_part_id: l.fee_part_id,
        amount: l.amount,
    }
}

fn describe(lines: &[Derived]) -> String {
    let parts: Vec<String> = lines
        .iter()
        .map(|d| {
            let mut s = format!("{}", d.amount);
            if let Some(f) = d.fund_id {
                s.push_str(&format!(" fund {f}"));
            }
            if let Some(l) = d.location_id {
                s.push_str(&format!(" location {l}"));
            }
            if let Some(p) = d.fee_part_id {
                s.push_str(&format!(" part {p}"));
            }
            s
        })
        .collect();
    format!("[{}]", parts.join("; "))
}

fn same(mut expected: Vec<Derived>, mut got: Vec<Derived>) -> Result<(), LedgerError> {
    expected.sort();
    got.sort();
    if expected == got {
        Ok(())
    } else {
        Err(LedgerError::Misrouted {
            expected: describe(&expected),
            got: describe(&got),
        })
    }
}

fn rule(msg: impl Into<String>) -> LedgerError {
    LedgerError::Rule(msg.into())
}

/// Re-derives what the entry must contain from its source records and
/// refuses it if the lines differ. Runs before anything is written.
fn check_routing(tx: &Transaction, e: &NewEntry) -> Result<(), LedgerError> {
    use EntryKind::*;
    let all: Vec<Derived> = e.lines.iter().map(as_derived).collect();
    if e.replaces_entry_id.is_some() && e.kind != Income {
        return Err(rule("only collections are corrected by replacement"));
    }
    if !e.payments.is_empty() && !matches!(e.kind, Income) {
        return Err(rule("only income entries carry payments"));
    }
    match e.kind {
        Income if e.payments.is_empty() => {
            let category = e
                .income_category_id
                .ok_or_else(|| rule("income needs a category"))?;
            let locations: BTreeSet<Option<i64>> = e.lines.iter().map(|l| l.location_id).collect();
            let location = match locations.into_iter().collect::<Vec<_>>().as_slice() {
                [Some(l)] => *l,
                _ => return Err(rule("income lands in exactly one location")),
            };
            let kind: Option<String> = tx
                .query_row(
                    "SELECT kind FROM income_category WHERE id = ?1",
                    [category],
                    |r| r.get(0),
                )
                .optional()?;
            if kind.as_deref() == Some("manual") {
                // No source record to derive from: the split is what the
                // treasurer typed, so only its shape can be checked.
                let mut funds = BTreeSet::new();
                for l in &e.lines {
                    if l.amount <= 0 {
                        return Err(rule("income must be more than zero"));
                    }
                    if l.fund_id.is_none() || l.fee_part_id.is_some() {
                        return Err(rule("manual income names a fund and no fee part"));
                    }
                    if !funds.insert(l.fund_id) {
                        return Err(rule("manual income names each fund once"));
                    }
                }
                return Ok(());
            }
            let total: i64 = e.lines.iter().map(|l| l.amount).sum();
            same(
                derive::category_lines(tx, category, total, location, e.semester_id)?,
                all,
            )
        }
        Income => {
            if e.lines.iter().any(|l| l.payment.is_none()) {
                return Err(rule("every line of a collection belongs to a payment"));
            }
            let mut targets = BTreeSet::new();
            for (i, p) in e.payments.iter().enumerate() {
                if p.amount <= 0 {
                    return Err(rule("a payment must be more than zero"));
                }
                if !targets.insert((p.enrollment_id, p.promissory_note_id, p.fine_id)) {
                    return Err(rule("one receipt pays each enrollment, note or fine once"));
                }
                let got: Vec<Derived> = e
                    .lines
                    .iter()
                    .filter(|l| l.payment == Some(i))
                    .map(as_derived)
                    .collect();
                let expected = if let Some(en) = p.enrollment_id {
                    derive::enrollment_lines(tx, en, p.amount, e.semester_id)?
                } else if let Some(note) = p.promissory_note_id {
                    let (amount, lines) =
                        derive::note_lines(tx, note, &e.entry_date, e.semester_id)?;
                    if amount != p.amount {
                        return Err(rule(format!(
                            "a promissory note is paid in full, once: {amount}"
                        )));
                    }
                    lines
                } else if let Some(fine) = p.fine_id {
                    let (amount, lines) = derive::fine_lines(tx, fine, e.semester_id)?;
                    if amount != p.amount {
                        return Err(rule(format!("a fine is paid in full: {amount}")));
                    }
                    lines
                } else {
                    return Err(rule("a payment must name what it pays"));
                };
                same(expected, got)?;
            }
            Ok(())
        }
        Disbursement => {
            let x = e
                .expense_id
                .ok_or_else(|| rule("a release names its expense"))?;
            let (resolution, expected) = derive::release_lines(tx, x)?;
            if e.resolution_id != Some(resolution) {
                return Err(rule("a release cites its expense's resolution"));
            }
            same(expected, all)
        }
        CashReturn => {
            let x = e
                .expense_id
                .ok_or_else(|| rule("a cash return names its expense"))?;
            same(derive::cash_return_lines(tx, x)?, all)
        }
        LocationTransfer => {
            if e.lines.iter().any(|l| l.fund_id.is_some()) {
                return Err(rule("moving cash between locations touches no fund"));
            }
            if let Some(x) = e.expense_id {
                let bank = e
                    .lines
                    .iter()
                    .find(|l| l.amount < 0)
                    .and_then(|l| l.location_id)
                    .ok_or_else(|| rule("a withdrawal takes cash out of a bank account"))?;
                same(derive::withdrawal_lines(tx, x, bank)?, all)
            } else {
                match e.lines.as_slice() {
                    [a, b] if a.amount == -b.amount && a.location_id != b.location_id => Ok(()),
                    _ => Err(rule(
                        "a transfer moves one amount from one location to another",
                    )),
                }
            }
        }
        FundTransfer => {
            if e.lines.iter().any(|l| l.location_id.is_some()) {
                return Err(rule("a fund transfer touches no location"));
            }
            Ok(())
        }
        BankAdjustment => match e.lines.as_slice() {
            [l] if l.fund_id.is_some()
                && l.location_id
                    .map(|loc| derive::location_kind(tx, loc))
                    .transpose()?
                    .as_deref()
                    == Some("bank") =>
            {
                Ok(())
            }
            _ => Err(rule(
                "a bank adjustment is one line on a bank account and a fund",
            )),
        },
        PettyCashSpend => {
            let document = e
                .document_id
                .ok_or_else(|| rule("a petty cash spend names its voucher"))?;
            let (resolution, expected) = derive::petty_cash_lines(tx, document)?;
            if e.resolution_id != Some(resolution) {
                return Err(rule(
                    "a petty cash spend cites the resolution that set the budget",
                ));
            }
            same(expected, all)
        }
        OpeningBalance => {
            let started: bool = tx.query_row(
                // A reversed opening balance doesn't count: a mistyped one is
                // reversed and entered again.
                "SELECT EXISTS (SELECT 1 FROM journal_entry e
                                  LEFT JOIN journal_entry o ON o.id = e.reverses_entry_id
                                 WHERE e.semester_id = ?1 AND e.kind <> 'opening_balance'
                                   AND NOT (e.kind = 'reversal' AND o.kind = 'opening_balance'))",
                [e.semester_id],
                |r| r.get(0),
            )?;
            if started {
                return Err(rule(
                    "opening balances come before any other entry in the semester",
                ));
            }
            // The database refuses this too, with words nobody would see.
            let later: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM semester WHERE status = 'closed')",
                [],
                |r| r.get(0),
            )?;
            if later {
                return Err(rule(
                    "opening balances are only for the first semester in OrgFin",
                ));
            }
            Ok(())
        }
        SemesterClose | Turnover => {
            let role = if e.kind == SemesterClose {
                "previous_semester"
            } else {
                "previous_administration"
            };
            let mut targets = 0;
            for l in &e.lines {
                let fund = match (l.fund_id, l.location_id) {
                    (Some(f), None) => f,
                    _ => return Err(rule("closing entries move funds only, never cash")),
                };
                let (sem, fund_role, status): (i64, Option<String>, String) = tx.query_row(
                    "SELECT f.semester_id, f.role, s.status FROM fund f JOIN semester s ON s.id = f.semester_id WHERE f.id = ?1",
                    [fund],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                if l.amount > 0 {
                    if sem == e.semester_id
                        || status == "closed"
                        || fund_role.as_deref() != Some(role)
                    {
                        return Err(rule(format!(
                            "leftovers go to the next semester's {role} fund"
                        )));
                    }
                    targets += 1;
                } else if sem != e.semester_id {
                    return Err(rule("closing entries empty this semester's funds"));
                }
            }
            if targets != 1 {
                return Err(rule("closing entries have exactly one receiving fund"));
            }
            Ok(())
        }
        // Checked in check_reversal; the database writes the mirror.
        Reversal => Ok(()),
    }
}

/// Checks that need the entry written.
fn check_after(tx: &Transaction, e: &NewEntry) -> Result<(), LedgerError> {
    if matches!(e.kind, EntryKind::SemesterClose | EntryKind::Turnover) {
        let left: i64 = tx.query_row(
            "SELECT COUNT(*) FROM fund_balance WHERE semester_id = ?1 AND balance <> 0",
            [e.semester_id],
            |r| r.get(0),
        )?;
        if left != 0 {
            return Err(rule("every fund of the closing semester must end at zero"));
        }
    }
    Ok(())
}

/// The DV cash check: every fund share of the expense must be covered by that
/// fund's current balance. Run before issuing a DV and again at release
/// (where [`post_entry`] enforces it anyway).
pub fn check_dv_cash(tx: &Transaction, expense_id: i64) -> Result<(), LedgerError> {
    let mut stmt = tx.prepare(
        "SELECT s.fund_id, b.name, b.balance, s.amount
           FROM expense_fund_share s JOIN fund_balance b ON b.fund_id = s.fund_id
          WHERE s.expense_id = ?1 ORDER BY s.fund_id",
    )?;
    let rows = stmt.query_map([expense_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    for row in rows {
        let (fund_id, fund, balance, share) = row?;
        if balance < share {
            return Err(LedgerError::FundShort {
                fund_id,
                fund,
                balance: balance - share,
            });
        }
    }
    Ok(())
}

/// Allocation warnings for a DV: fund shares larger than what remains
/// allocated to the project in that fund. Warns only; never blocks.
pub fn allocation_shortfalls(
    tx: &Transaction,
    expense_id: i64,
) -> Result<Vec<(i64, i64)>, LedgerError> {
    let mut stmt = tx.prepare(
        "SELECT s.fund_id, s.amount - COALESCE(r.remaining, 0)
           FROM expense_fund_share s
           JOIN expense x ON x.id = s.expense_id
           LEFT JOIN project_fund_remaining r ON r.project_id = x.project_id AND r.fund_id = s.fund_id
          WHERE s.expense_id = ?1 AND s.amount > COALESCE(r.remaining, 0)
          ORDER BY s.fund_id",
    )?;
    let rows = stmt.query_map([expense_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Total of all funds minus total of all locations. Always zero in a healthy
/// database; checked at startup and before every backup.
pub fn books_difference(conn: &rusqlite::Connection) -> Result<i64, LedgerError> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN fund_id IS NOT NULL THEN amount ELSE 0 END), 0)
              - COALESCE(SUM(CASE WHEN location_id IS NOT NULL THEN amount ELSE 0 END), 0)
           FROM journal_line",
        [],
        |r| r.get(0),
    )?)
}
