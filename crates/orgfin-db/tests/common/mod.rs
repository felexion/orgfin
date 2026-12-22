// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared fixture: a JITS-style organization in 1st semester 2026-2027.
//! Officers and members are invented; fund names follow the JITS defaults.
//!
//! Uses rusqlite only (no orgfin_db items), so the crate's own unit tests can
//! include it too.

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
    let fines = fund("FINES", "Fines Fund", Some("fines"), false);
    let income = fund("INCOME", "Income Fund", None, false);
    let shirt = fund("SHIRT", "Department T-Shirt Fund", Some("tshirt"), false);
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

/// The pro rata rule from the spec, written out independently of
/// `orgfin_db::rules` so tests check the crate against a second copy:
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

pub struct Schedule {
    pub fee: i64,
    pub shirt: i64,
    /// (fee_part_id, fund_id, amount), in sort order.
    pub fee_parts: Vec<(i64, i64, i64)>,
    pub shirt_part: (i64, i64, i64),
    pub category_enroll: i64,
    pub category_pn: i64,
    pub category_igp: i64,
}

/// Fee schedule (only SA 215, MF 25 and P&P 75 are from the real JITS
/// schedule; the other two parts are illustrative):
///   Department Fee 650.00 = MF 25 + P&P 75 + SA 215 + STD 200 + MISC 135
///   Department T-Shirt 350.00 (optional) = SHIRT 350
/// plus income categories, IGP split 100% to the Income Fund.
pub fn schedule(conn: &Connection, o: &Org) -> Schedule {
    conn.execute(
        "INSERT INTO fee_item (semester_id, name, optional, sort_order) VALUES (?1, 'Department Fee', 0, 1)",
        [o.sem],
    )
    .unwrap();
    let fee = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO fee_item (semester_id, name, optional, sort_order) VALUES (?1, 'Department T-Shirt', 1, 2)",
        [o.sem],
    )
    .unwrap();
    let shirt = conn.last_insert_rowid();
    let part = |item: i64, fund: i64, amount: i64, order: i64| {
        conn.execute(
            "INSERT INTO fee_part (fee_item_id, fund_id, amount, sort_order) VALUES (?1, ?2, ?3, ?4)",
            params![item, fund, amount, order],
        )
        .unwrap();
        (conn.last_insert_rowid(), fund, amount)
    };
    let fee_parts = vec![
        part(fee, o.mf, 2500, 1),
        part(fee, o.pp, 7500, 2),
        part(fee, o.sa, 21500, 3),
        part(fee, o.std, 20000, 4),
        part(fee, o.misc, 13500, 5),
    ];
    let shirt_part = part(shirt, o.shirt, 35000, 1);
    conn.execute(
        "INSERT INTO fee_activity (fee_part_id, name, rate) VALUES (?1, 'Acquaintance Party', 15000)",
        [fee_parts[2].0],
    )
    .unwrap();
    let category = |code: &str, name: &str, kind: &str| {
        conn.execute(
            "INSERT INTO income_category (code, name, kind) VALUES (?1, ?2, ?3)",
            params![code, name, kind],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    let category_enroll = category("DEPT_FEES", "Department Fees", "enrollment");
    let category_pn = category(
        "RECEIVABLES",
        "Receivables / Promissory Collections",
        "promissory",
    );
    let category_igp = category("IGP", "Income-Generating Projects", "other");
    conn.execute(
        "INSERT INTO income_category_split (category_id, fund_template_id, share_bp)
         SELECT ?1, template_id, 10000 FROM fund WHERE id = ?2",
        params![category_igp, o.income],
    )
    .unwrap();
    Schedule {
        fee,
        shirt,
        fee_parts,
        shirt_part,
        category_enroll,
        category_pn,
        category_igp,
    }
}

pub fn member(conn: &Connection, student_id: &str, last: &str, first: &str) -> i64 {
    conn.execute(
        "INSERT INTO member (student_id, last_name, first_name, year_level, track, created_at)
         VALUES (?1, ?2, ?3, '2', 'Networks', ?4)",
        params![student_id, last, first, NOW],
    )
    .unwrap();
    conn.last_insert_rowid()
}

/// A journal line as (fund, location, fee part, amount).
pub type Line = (Option<i64>, Option<i64>, Option<i64>, i64);

/// Lines of an entry, in posting order.
pub fn entry_lines(conn: &Connection, entry: i64) -> Vec<Line> {
    let mut s = conn
        .prepare("SELECT fund_id, location_id, fee_part_id, amount FROM journal_line WHERE entry_id = ?1 ORDER BY id")
        .unwrap();
    s.query_map([entry], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// Issues a DV for the expense (fixed test number) and records it signed.
pub fn sign_dv(conn: &Connection, expense: i64, signed_on: &str) {
    conn.execute(
        "INSERT INTO document (doc_type, number, period_key, seq, issued_on, data_json, template_pack,
                               template_version, created_at)
         VALUES ('DV', 'TEST-DV-' || ?1, 'test', ?1, ?2, '{}', 'jits-default', '0.1.0', ?3)",
        params![expense, signed_on, NOW],
    )
    .unwrap();
    let dv = conn.last_insert_rowid();
    conn.execute(
        "UPDATE expense SET dv_document_id = ?1, dv_signed_on = ?2 WHERE id = ?3",
        params![dv, signed_on, expense],
    )
    .unwrap();
}

/// A resolution, a project with no proposal and an expense with one DV line
/// per fund share; DV signed. Returns (resolution, expense).
pub fn simple_expense(
    conn: &Connection,
    o: &Org,
    number: &str,
    shares: &[(i64, i64)],
) -> (i64, i64) {
    conn.execute(
        "INSERT INTO resolution (academic_year_id, number, title, adopted_on, sponsor_name, sponsor_position)
         VALUES (?1, ?2, 'A Resolution Authorizing a Budget Release', '2026-09-01', 'Gio Sponsor', 'Senator')",
        params![o.ay, number],
    )
    .unwrap();
    let res = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO project (semester_id, name, created_at) VALUES (?1, 'Project ' || ?2, ?3)",
        params![o.sem, number, NOW],
    )
    .unwrap();
    let project = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO expense (project_id, resolution_id, payee_name, payee_position, purpose, created_at)
         VALUES (?1, ?2, 'Gio Sponsor', 'Senator', 'Supplies', ?3)",
        params![project, res, NOW],
    )
    .unwrap();
    let expense = conn.last_insert_rowid();
    for (i, &(fund, amount)) in shares.iter().enumerate() {
        conn.execute(
            "INSERT INTO expense_line (expense_id, line_no, particulars, amount) VALUES (?1, ?2, 'Item', ?3)",
            params![expense, i as i64 + 1, amount],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO expense_fund_share (expense_id, fund_id, amount) VALUES (?1, ?2, ?3)",
            params![expense, fund, amount],
        )
        .unwrap();
    }
    sign_dv(conn, expense, "2026-09-02");
    (res, expense)
}

/// The next semester, planned, with this semester's funds copied from their
/// templates plus "Funds from the Previous Semester". Returns
/// (semester, previous-semester fund).
pub fn next_semester(conn: &Connection, o: &Org) -> (i64, i64) {
    conn.execute(
        "INSERT INTO semester (academic_year_id, term, starts_on, ends_on, expected_members)
         VALUES (?1, '2', '2027-01-11', '2027-05-28', 400)",
        [o.ay],
    )
    .unwrap();
    let sem2 = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO fund (semester_id, template_id, code, name, role, restricted)
         SELECT ?1, template_id, code, name, role, restricted FROM fund WHERE semester_id = ?2",
        params![sem2, o.sem],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO fund_template (code, name, role) VALUES ('PREV_SEM', 'Funds from the Previous Semester', 'previous_semester')",
        [],
    )
    .unwrap();
    let t = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO fund (semester_id, template_id, code, name, role)
         VALUES (?1, ?2, 'PREV_SEM', 'Funds from the Previous Semester', 'previous_semester')",
        params![sem2, t],
    )
    .unwrap();
    (sem2, conn.last_insert_rowid())
}

/// The fund in `semester` made from the same template as `fund`.
pub fn same_fund_in(conn: &Connection, fund: i64, semester: i64) -> i64 {
    conn.query_row(
        "SELECT f.id FROM fund f JOIN fund g ON g.template_id = f.template_id WHERE g.id = ?1 AND f.semester_id = ?2",
        params![fund, semester],
        |r| r.get(0),
    )
    .unwrap()
}
