// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared fixture: a JITS-style organization in 1st semester 2026-2027.
//! Officers and members are invented; fund names follow the JITS defaults.

#![allow(dead_code)]

use rusqlite::{params, Connection, Transaction};

pub const NOW: &str = "2026-12-21T00:00:00Z";

pub struct Org {
    pub ay: i64,
    pub sem: i64,
    pub bank: i64,
    pub cash: i64,
    pub petty: i64,
    pub prev_admin: i64,
    pub mf: i64,
    pub sa: i64,
    pub pp: i64,
    pub std: i64,
    pub misc: i64,
    pub fines: i64,
    pub income: i64,
    pub shirt: i64,
    pub overdue: i64,
}

pub fn seed(conn: &Connection) -> Org {
    conn.execute_batch(
        "INSERT INTO org (id, name, short_code, institution, created_at)
         VALUES (1, 'Junior Information Technology Society (sample)', 'JITS',
                 'Sample State University', '2026-12-21T00:00:00Z');
         INSERT INTO academic_year (code, label, starts_on, ends_on)
         VALUES ('2627', '2026-2027', '2026-08-01', '2027-07-31');",
    )
    .unwrap();
    let ay = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO semester (academic_year_id, term, starts_on, ends_on, enrollment_ends_on, status,
                               expected_members, pn_policy_ref)
         VALUES (?1, '1', '2026-08-10', '2026-12-18', '2026-08-31', 'open', 398,
                 'Res. No. 25-11, s. 2025-2026')",
        [ay],
    )
    .unwrap();
    let sem = conn.last_insert_rowid();

    for (role, name) in [
        ("treasurer", "Alex Sample"),
        ("associate_treasurer", "Bea Placeholder"),
        ("president", "Cris Example"),
        ("auditor", "Dana Testcase"),
        ("adviser", "Prof. Eli Fixture"),
    ] {
        conn.execute(
            "INSERT INTO officer (academic_year_id, role_key, full_name) VALUES (?1, ?2, ?3)",
            params![ay, role, name],
        )
        .unwrap();
    }

    let loc = |kind: &str, name: &str, bank: Option<&str>| {
        conn.execute(
            "INSERT INTO location (kind, name, bank_name, account_ref) VALUES (?1, ?2, ?3, ?4)",
            params![kind, name, bank, bank.map(|_| "1234")],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    let bank = loc("bank", "Bank (savings)", Some("Sample Bank"));
    let cash = loc("cash_on_hand", "Cash on Hand", None);
    let petty = loc("petty_cash", "Petty Cash", None);

    let fund = |code: &str, name: &str, role: Option<&str>, restricted: bool| {
        conn.execute(
            "INSERT INTO fund_template (code, name, role, restricted) VALUES (?1, ?2, ?3, ?4)",
            params![code, name, role, restricted],
        )
        .unwrap();
        let template = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO fund (semester_id, template_id, code, name, role, restricted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![sem, template, code, name, role, restricted],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    let prev_admin = fund(
        "PREV_ADMIN",
        "Funds from the Previous Administration",
        Some("previous_administration"),
        true,
    );
    let mf = fund("MF", "Membership Fee Fund", None, false);
    let sa = fund("SA", "Student Activities Fund", None, false);
    let pp = fund("PP", "Programs and Projects Fund", None, false);
    let std = fund("STD", "Support to Department Fund", None, false);
    let misc = fund("MISC", "Miscellaneous and Contingency Fund", None, false);
    let fines = fund("FINES", "Fines Fund", None, false);
    let income = fund("INCOME", "Income Fund", None, false);
    let shirt = fund("SHIRT", "Department T-Shirt Fund", None, false);
    let overdue = fund(
        "OVERDUE_PN",
        "Overdue Promissory Payment Fund",
        Some("overdue_promissory"),
        false,
    );

    Org {
        ay,
        sem,
        bank,
        cash,
        petty,
        prev_admin,
        mf,
        sa,
        pp,
        std,
        misc,
        fines,
        income,
        shirt,
        overdue,
    }
}

pub fn fund_balance(conn: &Connection, fund_id: i64) -> i64 {
    conn.query_row(
        "SELECT balance FROM fund_balance WHERE fund_id = ?1",
        [fund_id],
        |r| r.get(0),
    )
    .unwrap()
}

pub fn location_balance(conn: &Connection, location_id: i64) -> i64 {
    conn.query_row(
        "SELECT balance FROM location_balance WHERE location_id = ?1",
        [location_id],
        |r| r.get(0),
    )
    .unwrap()
}

pub fn entry_count(conn: &Connection) -> i64 {
    conn.query_row("SELECT count(*) FROM journal_entry", [], |r| r.get(0))
        .unwrap()
}

/// Asserts that `r` failed and that its message contains `needle`, so a test
/// can't pass on the wrong error.
pub fn expect_err<T: std::fmt::Debug, E: std::fmt::Display>(r: Result<T, E>, needle: &str) {
    match r {
        Ok(v) => panic!("expected an error containing {needle:?}, got Ok({v:?})"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains(needle), "expected {needle:?} in error: {msg}");
        }
    }
}

pub fn stage(conn: &Connection, expense_id: i64) -> String {
    conn.query_row(
        "SELECT stage FROM expense_status WHERE expense_id = ?1",
        [expense_id],
        |r| r.get(0),
    )
    .unwrap()
}

pub fn resolution(tx: &Transaction, ay: i64, number: &str, title: &str, adopted_on: &str) -> i64 {
    tx.execute(
        "INSERT INTO resolution (academic_year_id, number, title, adopted_on) VALUES (?1, ?2, ?3, ?4)",
        params![ay, number, title, adopted_on],
    )
    .unwrap();
    tx.last_insert_rowid()
}

/// The pro rata rule from the spec, as the TypeScript layer will implement it:
/// share_i = round_half_up(amount * part_i / total); the last part takes the
/// remainder, so the shares always sum to `amount`.
pub fn pro_rata(amount: i64, parts: &[i64]) -> Vec<i64> {
    let total: i64 = parts.iter().sum();
    let mut out = Vec::with_capacity(parts.len());
    let mut acc = 0;
    for (i, &p) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            out.push(amount - acc);
        } else {
            let v = (2 * amount as i128 * p as i128 + total as i128) / (2 * total as i128);
            out.push(v as i64);
            acc += v as i64;
        }
    }
    out
}

/// Contingency line: round_half_up(budget * bp / 10000).
pub fn contingency(budget: i64, bp: i64) -> i64 {
    (budget * bp + 5000) / 10000
}
