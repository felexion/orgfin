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
//! * afterwards, no touched fund and no touched location is below zero.
//!
//! On error nothing is written as long as the caller drops the transaction.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use rusqlite::{params, OptionalExtension, Transaction};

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
pub struct NewLine {
    pub fund_id: Option<i64>,
    pub location_id: Option<i64>,
    pub amount: i64,
    /// Index into [`NewEntry::payments`].
    pub payment: Option<usize>,
    pub fee_part_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct NewPayment {
    pub amount: i64,
    pub enrollment_id: Option<i64>,
    pub promissory_note_id: Option<i64>,
    pub fine_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewEntry {
    pub semester_id: i64,
    pub kind: EntryKind,
    pub entry_date: String,
    pub memo: Option<String>,
    pub reference: Option<String>,
    pub resolution_id: Option<i64>,
    pub expense_id: Option<i64>,
    pub project_id: Option<i64>,
    pub document_id: Option<i64>,
    pub reverses_entry_id: Option<i64>,
    pub income_category_id: Option<i64>,
    pub payments: Vec<NewPayment>,
    pub lines: Vec<NewLine>,
}

impl NewEntry {
    pub fn new(semester_id: i64, kind: EntryKind, entry_date: &str) -> Self {
        NewEntry {
            semester_id,
            kind,
            entry_date: entry_date.to_owned(),
            memo: None,
            reference: None,
            resolution_id: None,
            expense_id: None,
            project_id: None,
            document_id: None,
            reverses_entry_id: None,
            income_category_id: None,
            payments: Vec::new(),
            lines: Vec::new(),
        }
    }

    pub fn line(mut self, fund_id: Option<i64>, location_id: Option<i64>, amount: i64) -> Self {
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

/// Validates and writes one entry. Returns the new entry id.
pub fn post_entry(tx: &Transaction, entry: &NewEntry, now: &str) -> Result<i64, LedgerError> {
    check_shape(entry)?;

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

    tx.execute(
        "INSERT INTO journal_entry (semester_id, kind, entry_date, memo, reference, resolution_id,
             expense_id, project_id, document_id, reverses_entry_id, income_category_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            entry.semester_id,
            entry.kind.as_str(),
            entry.entry_date,
            entry.memo,
            entry.reference,
            entry.resolution_id,
            entry.expense_id,
            entry.project_id,
            entry.document_id,
            entry.reverses_entry_id,
            entry.income_category_id,
            now,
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
    let locations: BTreeSet<i64> = entry.lines.iter().filter_map(|l| l.location_id).collect();
    for &location_id in &locations {
        let (balance, name): (i64, String) = tx.query_row(
            "SELECT balance, name FROM location_balance WHERE location_id = ?1",
            [location_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if balance < 0 {
            return Err(LedgerError::LocationShort {
                location_id,
                location: name,
                balance,
            });
        }
    }

    Ok(entry_id)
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
