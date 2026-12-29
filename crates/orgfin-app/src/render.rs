// SPDX-License-Identifier: GPL-3.0-or-later
//! PDF rendering through Typst, with the bundled template pack and fonts.
//! Output never depends on what is installed on the laptop, and nothing is
//! fetched from the network.

use rusqlite::Connection;
use serde_json::{json, Value};
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::common::{internal, Res};
use crate::store::Store;

pub const PACK: &str = "jits-default";
pub const PACK_VERSION: &str = "0.3.0";

const LETTERHEAD: &str = include_str!("../templates/jits-default/letterhead.typ");
const DV: &str = include_str!("../templates/jits-default/dv.typ");
const LR: &str = include_str!("../templates/jits-default/lr.typ");
// Laid out before the first beta. Reports issued then keep that layout.
const LR_ALPHA: &str = include_str!("../templates/jits-default/lr-alpha.typ");
const CRR: &str = include_str!("../templates/jits-default/crr.typ");
const RER: &str = include_str!("../templates/jits-default/rer.typ");
const AR: &str = include_str!("../templates/jits-default/ar.typ");
const PCV: &str = include_str!("../templates/jits-default/pcv.typ");
const MEMBERS: &str = include_str!("../templates/jits-default/members.typ");
const PN: &str = include_str!("../templates/jits-default/pn.typ");
const CLEARANCE: &str = include_str!("../templates/jits-default/clearance.typ");
const STATEMENT: &str = include_str!("../templates/jits-default/statement.typ");
const BALANCES: &str = include_str!("../templates/jits-default/balances.typ");
const MEMBER_DATA: &str = include_str!("../templates/jits-default/member-data.typ");
const NOTICE: &str = include_str!("../templates/jits-default/notice.typ");
const SOC: &str = include_str!("../templates/jits-default/soc.typ");
const CASHFLOW: &str = include_str!("../templates/jits-default/cashflow.typ");
const MOVEMENT: &str = include_str!("../templates/jits-default/movement.typ");
const PLAN: &str = include_str!("../templates/jits-default/plan.typ");
const PACKET: &str = include_str!("../templates/jits-default/packet.typ");
const MEETING: &str = include_str!("../templates/jits-default/meeting.typ");
const TURNOVER: &str = include_str!("../templates/jits-default/turnover.typ");
const RECOVERY: &str = include_str!("../templates/jits-default/recovery.typ");

const FONTS: [&[u8]; 4] = [
    include_bytes!("../fonts/Arimo_400Regular.ttf"),
    include_bytes!("../fonts/Arimo_400Regular_Italic.ttf"),
    include_bytes!("../fonts/Arimo_700Bold.ttf"),
    include_bytes!("../fonts/Arimo_700Bold_Italic.ttf"),
];

/// Renders a document whose data holds a `letterhead`. Image ids become files
/// the template can read.
pub fn render(conn: &Connection, store: &Store, template: &str, data: &Value) -> Res<Vec<u8>> {
    render_with(
        conn,
        store,
        template,
        data,
        Vec::new(),
        &PdfOptions::default(),
    )
}

/// The same, with more files the template can read by name.
pub(crate) fn render_with(
    conn: &Connection,
    store: &Store,
    template: &str,
    data: &Value,
    mut files: Vec<(String, Vec<u8>)>,
    options: &PdfOptions,
) -> Res<Vec<u8>> {
    let mut data = data.clone();
    if let Some(images) = data["letterhead"]["images"].as_object_mut() {
        for (slot, value) in images.iter_mut() {
            let Some(id) = value.as_i64() else { continue };
            let (_, bytes) = store.read(conn, id)?;
            let size = imagesize::blob_size(&bytes)
                .map_err(|e| internal(format!("The {slot} image can't be read: {e}")))?;
            let ext = match imagesize::image_type(&bytes) {
                Ok(imagesize::ImageType::Png) => "png",
                Ok(imagesize::ImageType::Webp) => "webp",
                _ => "jpg",
            };
            let name = format!("{slot}.{ext}");
            // Height over width, so the page can reserve room for it.
            *value =
                json!({ "file": name, "ratio": size.height as f64 / size.width.max(1) as f64 });
            files.push((name, bytes));
        }
    }
    compile(template, &data, files, options)
}

/// Renders a document that needs no stored files.
pub fn render_plain(template: &str, data: &Value) -> Res<Vec<u8>> {
    compile(template, data, Vec::new(), &PdfOptions::default())
}

fn compile(
    template: &str,
    data: &Value,
    mut files: Vec<(String, Vec<u8>)>,
    options: &PdfOptions,
) -> Res<Vec<u8>> {
    let main = match template {
        "dv" => DV,
        "lr" => LR,
        "lr-alpha" => LR_ALPHA,
        "crr" => CRR,
        "rer" => RER,
        "ar" => AR,
        "pcv" => PCV,
        "members" => MEMBERS,
        "pn" => PN,
        "clearance" => CLEARANCE,
        "statement" => STATEMENT,
        "balances" => BALANCES,
        "member-data" => MEMBER_DATA,
        "notice" => NOTICE,
        "soc" => SOC,
        "cashflow" => CASHFLOW,
        "movement" => MOVEMENT,
        "plan" => PLAN,
        "packet" => PACKET,
        "meeting" => MEETING,
        "turnover" => TURNOVER,
        "recovery" => RECOVERY,
        other => return Err(internal(format!("no template named {other}"))),
    };
    files.push(("data.json".to_owned(), serde_json::to_vec(data)?));
    let engine = TypstEngine::builder()
        .main_file(main)
        .fonts(FONTS)
        .with_static_source_file_resolver([("letterhead.typ", LETTERHEAD)])
        .with_static_file_resolver(
            files
                .iter()
                .map(|(name, bytes)| (name.as_str(), bytes.clone())),
        )
        .build();
    let doc: PagedDocument = engine
        .compile()
        .output
        .map_err(|e| internal(format!("The document could not be laid out: {e}")))?;
    typst_pdf::pdf(&doc, options)
        .map_err(|e| internal(format!("The PDF could not be written: {e:?}")))
}
