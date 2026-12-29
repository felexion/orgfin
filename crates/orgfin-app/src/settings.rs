// SPDX-License-Identifier: GPL-3.0-or-later
//! First-run setup and the settings that can change afterwards.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{
    audit, check_order, clean, internal, now, open_semester, parse_date, required, rule, Res,
};
use crate::courses::{self, Course, CourseInput};
use crate::store::{read_image, Store};
use crate::text::php;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Organization {
    pub name: String,
    pub short_code: String,
    pub parent_unit: Option<String>,
    pub institution: Option<String>,
    pub contact: Option<String>,
    pub contingency_bp: i64,
    pub receipt_due_days: i64,
    pub liquidation_due_days: i64,
    /// Who members ask about their data, as the privacy notice prints it.
    pub privacy_contact: Option<String>,
    /// How long a member's details are kept after their last record.
    pub retention_years: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcademicYear {
    /// `2026-2027`; the code `2627` is taken from it.
    pub label: String,
    pub starts_on: String,
    /// Planned, if it is known.
    pub ends_on: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemesterInput {
    pub term: String,
    pub starts_on: String,
    /// Planned, if it is known. Of a closed semester, the day it closed.
    pub ends_on: Option<String>,
    pub enrollment_ends_on: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Officer {
    pub role: String,
    pub full_name: String,
    pub printed_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundInput {
    pub code: String,
    pub name: String,
    pub role: Option<String>,
    pub restricted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationInput {
    pub kind: String,
    pub name: String,
    pub bank_name: Option<String>,
    pub account_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSetup {
    pub paper: String,
    pub half_page: bool,
    pub margin_top_mm: i64,
    pub margin_bottom_mm: i64,
    pub margin_left_mm: i64,
    pub margin_right_mm: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInput {
    pub organization: Organization,
    pub courses: Vec<CourseInput>,
    pub academic_year: AcademicYear,
    pub semester: SemesterInput,
    pub officers: Vec<Officer>,
    pub funds: Vec<FundInput>,
    pub locations: Vec<LocationInput>,
    pub page: PageSetup,
}

/// The JITS fund list, offered as the starting point of the setup wizard.
pub fn default_funds() -> Vec<FundInput> {
    [
        (
            "PREV_ADMIN",
            "Funds from the Previous Administration",
            Some("previous_administration"),
            true,
        ),
        (
            "PREV_SEM",
            "Funds from the Previous Semester",
            Some("previous_semester"),
            false,
        ),
        ("MF", "Membership Fee Fund", None, false),
        ("SA", "Student Activities Fund", None, false),
        ("PP", "Programs and Projects Fund", None, false),
        ("STD", "Support to Department Fund", None, false),
        ("MISC", "Miscellaneous and Contingency Fund", None, false),
        ("FINES", "Fines Fund", Some("fines"), false),
        ("INCOME", "Income Fund", None, false),
        ("SHIRT", "Department T-Shirt Fund", Some("tshirt"), false),
        (
            "OVERDUE_PN",
            "Overdue Promissory Payment Fund",
            Some("overdue_promissory"),
            false,
        ),
    ]
    .into_iter()
    .map(|(code, name, role, restricted)| FundInput {
        code: code.to_owned(),
        name: name.to_owned(),
        role: role.map(str::to_owned),
        restricted,
    })
    .collect()
}

/// Income categories of the alpha: every split is typed by the treasurer.
const MANUAL_CATEGORIES: [(&str, &str); 6] = [
    ("M_FEES", "Department Fees"),
    ("M_SHIRTS", "Department Shirts Collection"),
    ("M_FINES", "Fines Collection"),
    ("M_RECEIVABLES", "Receivables / Promissory Collections"),
    ("M_IGP", "Income-Generating Projects"),
    ("M_OTHER", "Other Income"),
];

pub fn is_configured(conn: &Connection) -> Res<bool> {
    Ok(conn.query_row("SELECT EXISTS (SELECT 1 FROM org)", [], |r| r.get(0))?)
}

fn check_organization(o: &Organization) -> Res<()> {
    required("The organization name", &o.name)?;
    let code = &o.short_code;
    if code.is_empty()
        || code.len() > 16
        || !code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(rule(
            "The short code is 1 to 16 capital letters or digits, such as SCS.",
        ));
    }
    if !(0..=10_000).contains(&o.contingency_bp) {
        return Err(rule("Contingency must be between 0% and 100%."));
    }
    if o.receipt_due_days < 0 || o.liquidation_due_days < 0 {
        return Err(rule("Deadlines can't be negative."));
    }
    if o.retention_years.is_some_and(|y| !(0..=50).contains(&y)) {
        return Err(rule("Keep members' details for 0 to 50 years."));
    }
    Ok(())
}

fn check_page(p: &PageSetup) -> Res<()> {
    let (w, mut h) = match p.paper.as_str() {
        "a4" => (210, 297),
        "letter" => (216, 279),
        "long" => (216, 330),
        _ => return Err(rule("Choose A4, Letter or Long paper.")),
    };
    if p.half_page {
        h /= 2;
    }
    let margins = [
        p.margin_top_mm,
        p.margin_bottom_mm,
        p.margin_left_mm,
        p.margin_right_mm,
    ];
    if margins.iter().any(|m| !(0..=100).contains(m))
        || w - p.margin_left_mm - p.margin_right_mm < 100
        || h - p.margin_top_mm - p.margin_bottom_mm < 60
    {
        return Err(rule("These margins leave too little room on the page."));
    }
    Ok(())
}

/// `2026-2027` to `2627`.
fn year_code(label: &str) -> Res<String> {
    let bad = || rule("Write the academic year like 2026-2027.");
    let (a, b) = label.split_once('-').ok_or_else(bad)?;
    let digits = |s: &str| s.len() == 4 && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(a) || !digits(b) {
        return Err(bad());
    }
    let (x, y): (u16, u16) = (a.parse().map_err(|_| bad())?, b.parse().map_err(|_| bad())?);
    if y != x + 1 {
        return Err(bad());
    }
    Ok(format!("{}{}", &a[2..], &b[2..]))
}

/// Checks when a year or semester starts and, if it is known, ends. Returns the end.
fn check_days(what: &str, starts_on: &str, ends_on: &Option<String>) -> Res<Option<String>> {
    let start = format!("{what}'s start");
    parse_date(&start, starts_on)?;
    let end = clean(ends_on);
    if let Some(end) = &end {
        check_order(&start, starts_on, &format!("{what}'s end"), end)?;
        if end == starts_on {
            return Err(rule(
                "A year or semester can't start and end on the same day.",
            ));
        }
    }
    Ok(end)
}

/// Checks an academic year and returns its code and its planned end.
pub(crate) fn check_year(y: &AcademicYear) -> Res<(String, Option<String>)> {
    let code = year_code(y.label.trim())?;
    let end = check_days("The academic year", &y.starts_on, &y.ends_on)?;
    Ok((code, end))
}

/// Checks a semester's term and dates. Returns its planned end and when
/// enrollment ends.
pub(crate) fn check_semester(s: &SemesterInput) -> Res<(Option<String>, Option<String>)> {
    if !["1", "2", "summer"].contains(&s.term.as_str()) {
        return Err(rule("Choose the 1st semester, 2nd semester or summer."));
    }
    let end = check_days("The semester", &s.starts_on, &s.ends_on)?;
    let enrollment_ends = clean(&s.enrollment_ends_on);
    if let Some(d) = &enrollment_ends {
        parse_date("The end of enrollment", d)?;
    }
    Ok((end, enrollment_ends))
}

/// Sets up the whole organization in one transaction: profile, academic year,
/// an open semester, officers, funds, locations, income categories, paper.
pub fn setup(conn: &mut Connection, input: &SetupInput) -> Res<()> {
    let tx = conn.transaction()?;
    if is_configured(&tx)? {
        return Err(rule("OrgFin is already set up."));
    }
    let o = &input.organization;
    check_organization(o)?;
    let y = &input.academic_year;
    let label = y.label.trim();
    let (code, year_end) = check_year(y)?;
    let s = &input.semester;
    let (end, enrollment_ends) = check_semester(s)?;
    for role in ["treasurer", "president", "adviser"] {
        if !input
            .officers
            .iter()
            .any(|f| f.role == role && !f.full_name.trim().is_empty())
        {
            return Err(rule(format!(
                "The {role} signs every DV, so a name is required."
            )));
        }
    }
    if input.funds.is_empty() {
        return Err(rule("Keep at least one fund."));
    }
    let count = |k: &str| input.locations.iter().filter(|l| l.kind == k).count();
    if count("cash_on_hand") != 1 {
        return Err(rule("Exactly one Cash on Hand location is required."));
    }

    tx.execute(
        "INSERT INTO org (id, name, short_code, parent_unit, institution, contact, contingency_bp,
                          receipt_due_days, liquidation_due_days, created_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            o.name.trim(),
            o.short_code,
            clean(&o.parent_unit),
            clean(&o.institution),
            clean(&o.contact),
            o.contingency_bp,
            o.receipt_due_days,
            o.liquidation_due_days,
            now()
        ],
    )?;
    tx.execute(
        "INSERT INTO academic_year (code, label, starts_on, ends_on) VALUES (?1, ?2, ?3, ?4)",
        params![code, label, y.starts_on, year_end],
    )?;
    let ay = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO semester (academic_year_id, term, starts_on, ends_on, enrollment_ends_on, status)
         VALUES (?1, ?2, ?3, ?4, ?5, 'open')",
        params![ay, s.term, s.starts_on, end, enrollment_ends],
    )?;
    let sem = tx.last_insert_rowid();
    if o.retention_years.is_some() || clean(&o.privacy_contact).is_some() {
        write_privacy(&tx, o)?;
    }
    if !input.courses.is_empty() {
        courses::write(&tx, &input.courses)?;
    }
    write_officers(&tx, ay, &input.officers)?;
    for (i, f) in input.funds.iter().enumerate() {
        insert_fund(&tx, sem, f, i as i64)?;
    }
    for (i, l) in input.locations.iter().enumerate() {
        insert_location(&tx, l, i as i64)?;
    }
    for (i, (code, name)) in MANUAL_CATEGORIES.iter().enumerate() {
        tx.execute(
            "INSERT INTO income_category (code, name, kind, sort_order) VALUES (?1, ?2, 'manual', ?3)",
            params![code, name, i as i64],
        )?;
    }
    write_page(&tx, &input.page)?;
    let after = serde_json::to_value(input)?;
    audit(&tx, "setup", "org", Some(1), None, Some(after))?;
    tx.commit()?;
    Ok(())
}

fn write_privacy(conn: &Connection, o: &Organization) -> Res<()> {
    conn.execute(
        "UPDATE org SET privacy_contact = ?1, retention_years = ?2",
        params![clean(&o.privacy_contact), o.retention_years],
    )?;
    Ok(())
}

pub(crate) fn write_officers(conn: &Connection, ay: i64, officers: &[Officer]) -> Res<()> {
    for f in officers {
        let known: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM officer_role WHERE key = ?1)",
            [&f.role],
            |r| r.get(0),
        )?;
        if !known {
            return Err(rule(format!("Unknown officer role {}.", f.role)));
        }
        if f.full_name.trim().is_empty() {
            conn.execute(
                "DELETE FROM officer WHERE academic_year_id = ?1 AND role_key = ?2",
                params![ay, f.role],
            )?;
        } else {
            conn.execute(
                "INSERT INTO officer (academic_year_id, role_key, full_name, printed_title) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (academic_year_id, role_key)
                 DO UPDATE SET full_name = excluded.full_name, printed_title = excluded.printed_title",
                params![ay, f.role, f.full_name.trim(), clean(&f.printed_title)],
            )?;
        }
    }
    Ok(())
}

fn insert_fund(conn: &Connection, sem: i64, f: &FundInput, order: i64) -> Res<i64> {
    let name = required("The fund name", &f.name)?;
    let code = f.code.trim();
    if !code.starts_with(|c: char| c.is_ascii_uppercase())
        || !code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(rule(format!(
            "The code of {name} must be capital letters, digits or _, starting with a letter."
        )));
    }
    let taken: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM fund_template WHERE code = ?1 OR (role IS NOT NULL AND role = ?2))",
        params![code, f.role],
        |r| r.get(0),
    )?;
    if taken {
        return Err(rule(format!(
            "Another fund already uses the code {code} or the same role."
        )));
    }
    conn.execute(
        "INSERT INTO fund_template (code, name, role, restricted, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![code, name, f.role, f.restricted, order],
    )?;
    let template = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO fund (semester_id, template_id, code, name, role, restricted, sort_order)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![sem, template, code, name, f.role, f.restricted, order],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Leftovers go into the fund with this role, so a semester that follows
/// another needs it even when setup left it out.
pub(crate) fn ensure_fund(conn: &Connection, sem: i64, role: &str) -> Res<()> {
    let there: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM fund WHERE semester_id = ?1 AND role = ?2)",
        params![sem, role],
        |r| r.get(0),
    )?;
    if there {
        return Ok(());
    }
    let mut fund = default_funds()
        .into_iter()
        .find(|f| f.role.as_deref() == Some(role))
        .ok_or_else(|| internal("no default fund for leftovers"))?;
    let taken: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM fund_template WHERE code = ?1)",
        [&fund.code],
        |r| r.get(0),
    )?;
    if taken {
        fund.code.push_str("_LEFT");
    }
    insert_fund(conn, sem, &fund, 0)?;
    Ok(())
}

/// Checks a place as typed, and tidies it. `id` is the place being changed.
fn check_location(conn: &Connection, l: &LocationInput, id: Option<i64>) -> Res<LocationInput> {
    let name = required("The location name", &l.name)?;
    if !["bank", "cash_on_hand", "petty_cash"].contains(&l.kind.as_str()) {
        return Err(rule(
            "A location is a bank account, Cash on Hand or Petty Cash.",
        ));
    }
    let taken: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM location
                         WHERE (name = ?1 OR (kind = ?2 AND kind <> 'bank')) AND id IS NOT ?3)",
        params![name, l.kind, id],
        |r| r.get(0),
    )?;
    if taken {
        return Err(rule(format!("A location like {name} already exists.")));
    }
    let bank = l.kind == "bank";
    let account = clean(&l.account_ref).filter(|_| bank);
    if account.as_deref().is_some_and(|a| a.chars().count() > 4) {
        return Err(rule("Enter only the last 4 digits of the account number."));
    }
    Ok(LocationInput {
        kind: l.kind.clone(),
        name,
        bank_name: clean(&l.bank_name).filter(|_| bank),
        account_ref: account,
    })
}

fn insert_location(conn: &Connection, l: &LocationInput, order: i64) -> Res<i64> {
    let l = check_location(conn, l, None)?;
    conn.execute(
        "INSERT INTO location (kind, name, bank_name, account_ref, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![l.kind, l.name, l.bank_name, l.account_ref, order],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Writes the organization's default page setup.
fn write_page(conn: &Connection, p: &PageSetup) -> Res<()> {
    check_page(p)?;
    conn.execute(
        "INSERT INTO page_setup (doc_type, paper, half_page, margin_top_mm, margin_bottom_mm, margin_left_mm, margin_right_mm)
         VALUES (NULL, ?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (ifnull(doc_type, '')) DO UPDATE SET
             paper = excluded.paper, half_page = excluded.half_page,
             margin_top_mm = excluded.margin_top_mm, margin_bottom_mm = excluded.margin_bottom_mm,
             margin_left_mm = excluded.margin_left_mm, margin_right_mm = excluded.margin_right_mm",
        params![
            p.paper,
            p.half_page,
            p.margin_top_mm,
            p.margin_bottom_mm,
            p.margin_left_mm,
            p.margin_right_mm
        ],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fund {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub restricted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub bank_name: Option<String>,
    pub account_ref: Option<String>,
    pub balance: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficerRow {
    pub role: String,
    pub title: String,
    pub full_name: String,
    pub printed_title: Option<String>,
}

/// File names of the letterhead images in use.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Images {
    pub logo: Option<String>,
    pub header: Option<String>,
    pub footer: Option<String>,
    pub background: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub appearance: Appearance,
    pub organization: Organization,
    pub courses: Vec<Course>,
    pub academic_year: AcademicYear,
    pub semester: SemesterInput,
    /// A closed semester is shown, so nothing can change.
    pub closed: bool,
    pub officers: Vec<OfficerRow>,
    pub funds: Vec<Fund>,
    /// Where money can go. The closed bank accounts are apart.
    pub locations: Vec<Location>,
    pub closed_accounts: Vec<Location>,
    pub categories: Vec<Category>,
    pub page: PageSetup,
    pub images: Images,
    pub number_pattern: String,
    pub number_reset: String,
}

pub fn settings(conn: &Connection) -> Res<Settings> {
    let sem = open_semester(conn)?;
    let organization = conn.query_row(
        "SELECT name, short_code, parent_unit, institution, contact, contingency_bp, receipt_due_days,
                liquidation_due_days, privacy_contact, retention_years FROM org",
        [],
        |r| {
            Ok(Organization {
                name: r.get(0)?,
                short_code: r.get(1)?,
                parent_unit: r.get(2)?,
                institution: r.get(3)?,
                contact: r.get(4)?,
                contingency_bp: r.get(5)?,
                receipt_due_days: r.get(6)?,
                liquidation_due_days: r.get(7)?,
                privacy_contact: r.get(8)?,
                retention_years: r.get(9)?,
            })
        },
    )?;
    let (academic_year, semester) = conn.query_row(
        "SELECT y.label, y.starts_on, y.ends_on, s.term, s.starts_on, COALESCE(c.closed_on, s.ends_on),
                s.enrollment_ends_on
           FROM semester s JOIN academic_year y ON y.id = s.academic_year_id
           LEFT JOIN semester_closing c ON c.semester_id = s.id WHERE s.id = ?1",
        [sem.id],
        |r| {
            Ok((
                AcademicYear {
                    label: r.get(0)?,
                    starts_on: r.get(1)?,
                    ends_on: r.get(2)?,
                },
                SemesterInput {
                    term: r.get(3)?,
                    starts_on: r.get(4)?,
                    ends_on: r.get(5)?,
                    enrollment_ends_on: r.get(6)?,
                },
            ))
        },
    )?;
    let officers = conn
        .prepare(
            "SELECT k.key, k.title, COALESCE(o.full_name, ''), o.printed_title
               FROM officer_role k LEFT JOIN officer o ON o.role_key = k.key AND o.academic_year_id = ?1
              ORDER BY k.sort_order",
        )?
        .query_map([sem.ay_id], |r| {
            Ok(OfficerRow {
                role: r.get(0)?,
                title: r.get(1)?,
                full_name: r.get(2)?,
                printed_title: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let funds = conn
        .prepare(
            "SELECT id, code, name, restricted FROM fund WHERE semester_id = ?1 ORDER BY sort_order, id",
        )?
        .query_map([sem.id], |r| {
            Ok(Fund {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                restricted: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let places = |active: bool| -> Res<Vec<Location>> {
        Ok(conn
            .prepare(
                "SELECT l.id, l.kind, l.name, l.bank_name, l.account_ref, b.balance
                   FROM location l JOIN location_balance b ON b.location_id = l.id
                  WHERE l.active = ?1 ORDER BY l.sort_order, l.id",
            )?
            .query_map([active], |r| {
                Ok(Location {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    bank_name: r.get(3)?,
                    account_ref: r.get(4)?,
                    balance: r.get(5)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    };
    let categories = conn
        .prepare(
            "SELECT id, name FROM income_category WHERE kind = 'manual' AND active = 1 ORDER BY sort_order, id",
        )?
        .query_map([], |r| {
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let page = page_setup(conn, "DV")?.0;
    let file = |sql: &str| -> Res<Option<String>> {
        Ok(conn.query_row(sql, [], |r| r.get(0)).optional()?.flatten())
    };
    let page_file = |col: &str| {
        file(&format!(
            "SELECT a.file_name FROM page_setup p LEFT JOIN attachment a ON a.id = p.{col}_attachment_id
              WHERE p.doc_type IS NULL"
        ))
    };
    let images = Images {
        logo: file(
            "SELECT a.file_name FROM org o LEFT JOIN attachment a ON a.id = o.logo_attachment_id",
        )?,
        header: page_file("header")?,
        footer: page_file("footer")?,
        background: page_file("background")?,
    };
    let (number_pattern, number_reset) = conn.query_row(
        "SELECT pattern, reset_period FROM doc_type WHERE code = 'DV'",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(Settings {
        appearance: appearance(conn)?,
        organization,
        courses: courses::list(conn)?,
        academic_year,
        semester,
        closed: crate::semesters::viewed(conn)?.is_some(),
        officers,
        funds,
        locations: places(true)?,
        closed_accounts: places(false)?,
        categories,
        page,
        images,
        number_pattern,
        number_reset,
    })
}

/// Attachment ids of the header, footer and background images.
pub type PageImages = [Option<i64>; 3];

/// The page setup for a document type, falling back to the org default.
pub fn page_setup(conn: &Connection, doc_type: &str) -> Res<(PageSetup, PageImages)> {
    Ok(conn.query_row(
        "SELECT paper, half_page, margin_top_mm, margin_bottom_mm, margin_left_mm, margin_right_mm,
                header_attachment_id, footer_attachment_id, background_attachment_id
           FROM page_setup WHERE doc_type = ?1 OR doc_type IS NULL ORDER BY doc_type IS NULL LIMIT 1",
        [doc_type],
        |r| {
            Ok((
                PageSetup {
                    paper: r.get(0)?,
                    half_page: r.get(1)?,
                    margin_top_mm: r.get(2)?,
                    margin_bottom_mm: r.get(3)?,
                    margin_left_mm: r.get(4)?,
                    margin_right_mm: r.get(5)?,
                },
                [r.get(6)?, r.get(7)?, r.get(8)?],
            ))
        },
    )?)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInput {
    pub organization: Organization,
    pub officers: Vec<Officer>,
    pub page: PageSetup,
    pub number_pattern: String,
    pub number_reset: String,
}

/// Saves the profile, officers, page setup and document numbering. Issued documents
/// keep their own snapshot, so nothing already signed changes.
pub fn save_settings(conn: &mut Connection, input: &SettingsInput) -> Res<()> {
    let tx = conn.transaction()?;
    let before = serde_json::to_value(settings(&tx)?)?;
    let sem = open_semester(&tx)?;
    let o = &input.organization;
    check_organization(o)?;
    tx.execute(
        "UPDATE org SET name = ?1, short_code = ?2, parent_unit = ?3, institution = ?4, contact = ?5,
                        contingency_bp = ?6, receipt_due_days = ?7, liquidation_due_days = ?8",
        params![
            o.name.trim(),
            o.short_code,
            clean(&o.parent_unit),
            clean(&o.institution),
            clean(&o.contact),
            o.contingency_bp,
            o.receipt_due_days,
            o.liquidation_due_days
        ],
    )?;
    write_privacy(&tx, o)?;
    write_officers(&tx, sem.ay_id, &input.officers)?;
    write_page(&tx, &input.page)?;

    let pattern = input.number_pattern.trim();
    // Without the sequence, its period and the kind of document, two documents
    // would get the same number.
    let doc = pattern.contains("{doc}");
    let seq = pattern.contains("{seq}") || pattern.contains("{seq:");
    let year = match input.number_reset.as_str() {
        "academic_year" => pattern.contains("{ay}"),
        "calendar_year" => pattern.contains("{yyyy}") || pattern.contains("{yy}"),
        "never" => true,
        _ => return Err(rule("Unknown numbering period.")),
    };
    if !seq || !year || !doc {
        return Err(rule(
            "The number pattern needs {doc}, {seq} and the year it restarts in: {ay} for an academic year, {yyyy} for a calendar year.",
        ));
    }
    orgfin_db::numbering::render(pattern, &o.short_code, "DV", &sem.ay_code, "2026", 1)
        .map_err(|e| rule(e.to_string()))?;
    tx.execute(
        "UPDATE doc_type SET pattern = ?1, reset_period = ?2",
        params![pattern, input.number_reset],
    )?;
    let after = serde_json::to_value(input)?;
    audit(
        &tx,
        "save_settings",
        "org",
        Some(1),
        Some(before),
        Some(after),
    )?;
    tx.commit()?;
    Ok(())
}

pub fn add_location(conn: &mut Connection, l: &LocationInput) -> Res<i64> {
    let tx = conn.transaction()?;
    let id = insert_location(&tx, l, 100)?;
    let after = serde_json::to_value(l)?;
    audit(&tx, "add_location", "location", Some(id), None, Some(after))?;
    tx.commit()?;
    Ok(id)
}

/// Renames a place, or corrects its bank and the last digits of its number.
/// What kind of place it is never changes.
pub fn edit_location(conn: &mut Connection, id: i64, l: &LocationInput) -> Res<()> {
    let tx = conn.transaction()?;
    let before = tx
        .query_row(
            "SELECT kind, name, bank_name, account_ref FROM location WHERE id = ?1",
            [id],
            |r| {
                Ok(LocationInput {
                    kind: r.get(0)?,
                    name: r.get(1)?,
                    bank_name: r.get(2)?,
                    account_ref: r.get(3)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| rule("That place does not exist."))?;
    let l = LocationInput {
        kind: before.kind.clone(),
        ..l.clone()
    };
    let l = check_location(&tx, &l, Some(id))?;
    tx.execute(
        "UPDATE location SET name = ?1, bank_name = ?2, account_ref = ?3 WHERE id = ?4",
        params![l.name, l.bank_name, l.account_ref, id],
    )?;
    let (before, after) = (serde_json::to_value(before)?, serde_json::to_value(l)?);
    audit(
        &tx,
        "edit_location",
        "location",
        Some(id),
        Some(before),
        Some(after),
    )?;
    tx.commit()?;
    Ok(())
}

/// Closes a bank account, or opens it again. A closed one holds nothing and
/// takes no entries, and its old entries stay.
pub fn close_account(conn: &mut Connection, id: i64, closed: bool) -> Res<()> {
    let tx = conn.transaction()?;
    let (kind, name, balance): (String, String, i64) = tx
        .query_row(
            "SELECT kind, name, balance FROM location_balance WHERE location_id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| rule("That place does not exist."))?;
    if kind != "bank" {
        return Err(rule("Only a bank account can be closed."));
    }
    if closed && balance != 0 {
        return Err(rule(format!(
            "{name} still holds {}. Move it to another place first.",
            php(balance)
        )));
    }
    let n = tx.execute(
        "UPDATE location SET active = ?1 WHERE id = ?2 AND active <> ?1",
        params![!closed, id],
    )?;
    if n == 1 {
        let action = if closed {
            "close_account"
        } else {
            "reopen_account"
        };
        audit(&tx, action, "location", Some(id), None, None)?;
    }
    tx.commit()?;
    Ok(())
}

/// Adds an ordinary fund to the open semester. Funds with a role come from
/// setup.
pub fn add_fund(conn: &mut Connection, f: &FundInput) -> Res<i64> {
    let tx = conn.transaction()?;
    let sem = open_semester(&tx)?;
    let f = FundInput {
        role: None,
        ..f.clone()
    };
    let id = insert_fund(&tx, sem.id, &f, 100)?;
    let after = serde_json::to_value(&f)?;
    audit(&tx, "add_fund", "fund", Some(id), None, Some(after))?;
    tx.commit()?;
    Ok(id)
}

pub fn add_category(conn: &mut Connection, name: &str) -> Res<i64> {
    let name = required("The category name", name)?;
    let tx = conn.transaction()?;
    let next: i64 = tx.query_row(
        "SELECT COALESCE(MAX(id), 0) + 1 FROM income_category",
        [],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT INTO income_category (code, name, kind, sort_order) VALUES (?1, ?2, 'manual', ?3)",
        params![format!("M_{next}"), name, next],
    )?;
    let id = tx.last_insert_rowid();
    audit(
        &tx,
        "add_category",
        "income_category",
        Some(id),
        None,
        Some(json!({ "name": name })),
    )?;
    tx.commit()?;
    Ok(id)
}

/// How the app looks for this organization. Nothing printed uses it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Appearance {
    /// `#262626`. The window derives readable shades from it.
    pub accent: String,
    /// `light`, `dark` or `system`.
    pub theme: String,
}

pub fn appearance(conn: &Connection) -> Res<Appearance> {
    Ok(conn.query_row("SELECT accent, theme FROM org", [], |r| {
        Ok(Appearance {
            accent: r.get(0)?,
            theme: r.get(1)?,
        })
    })?)
}

pub fn set_appearance(conn: &mut Connection, a: &Appearance) -> Res<()> {
    let accent = a.accent.to_lowercase();
    let hex = accent.strip_prefix('#').unwrap_or_default();
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(rule("Write the color like #262626."));
    }
    if !["light", "dark", "system"].contains(&a.theme.as_str()) {
        return Err(rule("Choose the light, dark or system theme."));
    }
    let tx = conn.transaction()?;
    let before = serde_json::to_value(appearance(&tx)?)?;
    tx.execute(
        "UPDATE org SET accent = ?1, theme = ?2",
        params![accent, a.theme],
    )?;
    audit(
        &tx,
        "set_appearance",
        "org",
        Some(1),
        Some(before),
        Some(json!({ "accent": accent, "theme": a.theme })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Type and bytes of the organization's logo, for the sidebar.
pub fn logo(conn: &Connection, store: &Store) -> Res<Option<(String, Vec<u8>)>> {
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT a.id, a.mime FROM org o JOIN attachment a ON a.id = o.logo_attachment_id",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match row {
        Some((id, mime)) => Ok(Some((mime, store.read(conn, id)?.1))),
        None => Ok(None),
    }
}

/// Sets (`Some(path)`) or removes the logo, header, footer or background.
pub fn set_image(conn: &mut Connection, store: &Store, slot: &str, path: Option<&Path>) -> Res<()> {
    let sql = match slot {
        "logo" => "UPDATE org SET logo_attachment_id = ?1",
        "header" => "UPDATE page_setup SET header_attachment_id = ?1 WHERE doc_type IS NULL",
        "footer" => "UPDATE page_setup SET footer_attachment_id = ?1 WHERE doc_type IS NULL",
        "background" => {
            "UPDATE page_setup SET background_attachment_id = ?1 WHERE doc_type IS NULL"
        }
        _ => return Err(rule("Unknown image slot.")),
    };
    let tx = conn.transaction()?;
    let id = match path {
        Some(p) => {
            let (name, mime, bytes) = read_image(p)?;
            Some(store.attach(&tx, &name, mime, &bytes)?)
        }
        None => None,
    };
    tx.execute(sql, [id])?;
    audit(
        &tx,
        "set_image",
        "attachment",
        id,
        None,
        Some(json!({ "slot": slot })),
    )?;
    tx.commit()?;
    Ok(())
}
