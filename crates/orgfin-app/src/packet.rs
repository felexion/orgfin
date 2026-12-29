// SPDX-License-Identifier: GPL-3.0-or-later
//! The audit packet of a resolution: one PDF with the resolution, the DV, the
//! receipts and the liquidation report in order. It bundles papers that are
//! already on record, so it takes no number and is not stored.

use std::panic::{catch_unwind, AssertUnwindSafe};

use hayro_syntax::Pdf;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards};

use crate::common::{parse_date, rule, Res};
use crate::documents::document_pdf;
use crate::expenses::{self, Expense};
use crate::files::{self, Target};
use crate::liquidation;
use crate::notes::full_page;
use crate::render::render_with;
use crate::store::Store;
use crate::text::{long_date, php};

#[derive(Debug, Clone, Copy)]
enum Source {
    File(i64),
    Document(i64),
}

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    /// What it is, such as "Disbursement Voucher".
    pub what: String,
    /// Its number, or the name of the attached file.
    pub name: String,
    #[serde(skip)]
    source: Source,
}

#[derive(Debug, Clone, Serialize)]
pub struct Packet {
    /// In the order they are bound.
    pub parts: Vec<Part>,
    /// What an auditor would look for and won't find.
    pub missing: Vec<String>,
    /// What else to know, such as a cancelled DV.
    pub notes: Vec<String>,
}

impl Packet {
    fn document(&mut self, what: &str, id: Option<i64>, number: &Option<String>) {
        if let (Some(id), Some(number)) = (id, number) {
            self.parts.push(Part {
                what: what.into(),
                name: number.clone(),
                source: Source::Document(id),
            });
        }
    }

    fn files(&mut self, conn: &Connection, what: &str, target: Target) -> Res<usize> {
        let files = files::list(conn, target)?;
        let count = files.len();
        self.parts.extend(files.into_iter().map(|f| Part {
            what: what.into(),
            name: f.name,
            source: Source::File(f.id),
        }));
        Ok(count)
    }
}

/// What the packet of a resolution would hold now.
pub fn contents(conn: &Connection, resolution: i64) -> Res<Packet> {
    Ok(gather(conn, resolution)?.0)
}

/// The packet, and the expense that the resolution released money for.
fn gather(conn: &Connection, resolution: i64) -> Res<(Packet, Option<Expense>)> {
    let mut p = Packet {
        parts: Vec::new(),
        missing: Vec::new(),
        notes: Vec::new(),
    };
    if p.files(conn, "Resolution", Target::Resolution(resolution))? == 0 {
        p.missing
            .push("The signed resolution is not attached.".into());
    }
    let expenses: Vec<i64> = conn
        .prepare("SELECT id FROM expense WHERE resolution_id = ?1 ORDER BY id")?
        .query_map([resolution], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut live = None;
    for id in expenses {
        let x = expenses::load(conn, id)?;
        if x.cancelled_on.is_none() {
            live = Some(x);
        } else if let Some(number) = &x.dv_number {
            p.notes.push(format!(
                "DV No. {number} was cancelled{}.",
                x.cancel_reason
                    .as_deref()
                    .map(|r| format!(": {}", r.trim_end_matches('.')))
                    .unwrap_or_default()
            ));
        }
    }
    let Some(x) = live else {
        let petty: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM allocation_entry WHERE resolution_id = ?1 AND kind = 'petty_cash')",
            [resolution],
            |r| r.get(0),
        )?;
        let moved: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM journal_entry e JOIN journal_entry_audit a ON a.entry_id = e.id
                             WHERE e.resolution_id = ?1 AND e.kind = 'fund_transfer' AND a.status = 'active')",
            [resolution],
            |r| r.get(0),
        )?;
        p.notes.push(
            if moved {
                "This resolution moved money between funds. No cash was paid out."
            } else if petty {
                "This resolution set up or refilled petty cash. Its vouchers are kept separately."
            } else {
                "No payment was made under this resolution."
            }
            .into(),
        );
        return Ok((p, None));
    };
    if x.dv_document_id.is_none() {
        p.missing.push("The DV is not made yet.".into());
        return Ok((p, Some(x)));
    }
    p.document("Disbursement Voucher", x.dv_document_id, &x.dv_number);
    p.document(
        "Reimbursement Expense Receipt",
        x.rer_document_id,
        &x.rer_number,
    );
    let mut proofs = 0;
    let mut seen = Vec::new();
    for r in liquidation::receipts(conn, &x)? {
        // The items of one receipt share its paper.
        if r.ar_document_id.is_none() || seen.contains(&r.ar_document_id) {
            continue;
        }
        seen.push(r.ar_document_id);
        proofs += 1;
        p.document("Acknowledgement Receipt", r.ar_document_id, &r.ar_number);
    }
    proofs += p.files(conn, "Receipt or proof", Target::Expense(x.id))?;
    if proofs == 0 && x.kind != "supplemental" {
        p.missing
            .push("No receipt is attached to the expense.".into());
    }
    // An additional payment is liquidated with the expense it adds to.
    let main = x.parent_id.unwrap_or(x.id);
    if x.kind == "supplemental" {
        p.notes.push(format!(
            "This payment adds to DV No. {}, and shares its liquidation report.",
            x.parent_dv.as_deref().unwrap_or_default()
        ));
    }
    let (crr, crr_number, lr, lr_number): (
        Option<i64>,
        Option<String>,
        Option<i64>,
        Option<String>,
    ) = conn.query_row(
        "SELECT x.crr_document_id, c.number, x.lr_document_id, l.number FROM expense x
               LEFT JOIN document c ON c.id = x.crr_document_id
               LEFT JOIN document l ON l.id = x.lr_document_id WHERE x.id = ?1",
        [main],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    if x.kind != "supplemental" {
        p.document("Cash Return Receipt", crr, &crr_number);
        let more: Vec<(Option<String>, Option<String>)> = conn
            .prepare(
                "SELECT d.number, r.number FROM expense a LEFT JOIN document d ON d.id = a.dv_document_id
                   LEFT JOIN resolution r ON r.id = a.resolution_id
                  WHERE a.parent_expense_id = ?1 AND a.cancelled_on IS NULL AND a.dv_document_id IS NOT NULL
                  ORDER BY a.id",
            )?
            .query_map([x.id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (dv, res) in more {
            p.notes.push(format!(
                "DV No. {} paid what was spent above the release. It is in the packet of Resolution No. {}.",
                dv.unwrap_or_default(),
                res.unwrap_or_default()
            ));
        }
    }
    p.document("Liquidation Report", lr, &lr_number);
    if lr.is_none() {
        p.missing
            .push("The liquidation report is not made yet.".into());
    }
    Ok((p, Some(x)))
}

struct Loaded {
    what: String,
    name: String,
    file: String,
    bytes: Vec<u8>,
    /// None for a picture.
    pages: Option<usize>,
}

/// Binds the packet into one PDF. Returns the file's name without extension,
/// and the PDF. A file that can't be bound is named on the first page.
pub fn build(
    conn: &Connection,
    store: &Store,
    resolution: i64,
    today: &str,
) -> Res<(String, Vec<u8>)> {
    parse_date("Today", today)?;
    let head = conn
        .query_row(
            "SELECT r.number, r.title, r.adopted_on, r.sponsor_name, y.label FROM resolution r
               JOIN academic_year y ON y.id = r.academic_year_id WHERE r.id = ?1",
            [resolution],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| rule("That resolution does not exist."))?;
    let (number, title, adopted, sponsor, year) = head;
    let (packet, expense) = gather(conn, resolution)?;

    let mut good = Vec::new();
    let mut bad = Vec::new();
    for (n, part) in packet.parts.iter().enumerate() {
        let read = match part.source {
            Source::File(id) => files::read(conn, store, id).map(|(_, ext, bytes)| (ext, bytes)),
            Source::Document(id) => document_pdf(conn, store, id).map(|(_, _, pdf)| ("pdf", pdf)),
        };
        let loaded = read.ok().and_then(|(ext, bytes)| {
            Some(Loaded {
                what: part.what.clone(),
                name: part.name.clone(),
                file: format!("part-{n}.{ext}"),
                pages: if ext == "pdf" {
                    Some(count_pages(&bytes)?)
                } else {
                    None
                },
                bytes,
            })
        });
        match loaded {
            Some(l) => good.push(l),
            None => bad.push(part.name.clone()),
        }
    }

    let money = match &expense {
        Some(x) if x.released_on.is_some() && x.kind != "supplemental" => {
            let l = liquidation::get(conn, x.id, today)?;
            Some((l.row.released, l.row.spent))
        }
        _ => None,
    };
    let budgets: Vec<(String, String, i64)> = conn
        .prepare(
            "SELECT p.name, f.name, SUM(l.amount) FROM allocation_line l
               JOIN allocation_entry a ON a.id = l.entry_id
               JOIN project p ON p.id = l.project_id JOIN fund f ON f.id = l.fund_id
              WHERE a.resolution_id = ?1 AND a.kind <> 'closeout'
              GROUP BY p.id, f.id HAVING SUM(l.amount) <> 0 ORDER BY p.id, f.sort_order, f.id",
        )?
        .query_map([resolution], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut data = json!({
        "number": number,
        "title": title,
        "adopted": long_date(&adopted),
        "year": year,
        "sponsor": sponsor,
        "made": long_date(today),
        "project": expense.as_ref().map(|x| &x.project),
        "payee": expense.as_ref().map(|x| &x.payee_name),
        "amount": expense.as_ref().map(|x| php(x.total)),
        "released": money.map(|m| php(m.0)),
        "spent": money.map(|m| php(m.1)),
        "budgets": budgets.iter().map(|(project, fund, amount)| json!({
            "project": project, "fund": fund, "amount": php(*amount),
        })).collect::<Vec<_>>(),
        "missing": packet.missing,
        "notes": packet.notes,
        "letterhead": full_page(conn)?,
    });

    let bound = match bind(conn, store, &mut data, &good, &bad) {
        Some(pdf) => pdf,
        // Some scan can't be bound. Find it by trying each one alone.
        None => {
            let (fits, fails): (Vec<_>, Vec<_>) = good.into_iter().partition(|l| {
                bind(conn, store, &mut data, std::slice::from_ref(l), &[]).is_some()
            });
            bad.extend(fails.into_iter().map(|l| l.name));
            bind(conn, store, &mut data, &fits, &bad)
                .ok_or_else(|| rule("The packet could not be made. Open its papers one by one."))?
        }
    };
    let safe: String = number
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .take(40)
        .collect();
    Ok((format!("Audit packet, Resolution No. {safe}"), bound))
}

/// Reading a damaged scan may even panic, which must not take the app down.
fn count_pages(pdf: &[u8]) -> Option<usize> {
    let pages = catch_unwind(AssertUnwindSafe(|| {
        Pdf::new(pdf.to_vec()).ok().map(|d| d.pages().len())
    }))
    .ok()??;
    (pages > 0).then_some(pages)
}

fn bind(
    conn: &Connection,
    store: &Store,
    data: &mut Value,
    parts: &[Loaded],
    unreadable: &[String],
) -> Option<Vec<u8>> {
    data["parts"] = parts
        .iter()
        .map(|l| json!({ "what": l.what, "name": l.name, "file": l.file, "pages": l.pages }))
        .collect();
    data["unreadable"] = json!(unreadable);
    // A PDF can hold pages only of its own version or older, and few scanners
    // write version 2.0.
    let newer = PdfOptions {
        standards: PdfStandards::new(&[PdfStandard::V_2_0]).ok()?,
        ..Default::default()
    };
    [PdfOptions::default(), newer].iter().find_map(|options| {
        let files = parts
            .iter()
            .map(|l| (l.file.clone(), l.bytes.clone()))
            .collect();
        catch_unwind(AssertUnwindSafe(|| {
            render_with(conn, store, "packet", data, files, options)
        }))
        .ok()?
        .ok()
    })
}
