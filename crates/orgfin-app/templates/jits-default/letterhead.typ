// SPDX-License-Identifier: GPL-3.0-or-later
// Paper, margins and letterhead images, shared by every document.

#let papers = (
  a4: (210mm, 297mm),
  letter: (8.5in, 11in),
  long: (8.5in, 13in),
)

// Printed at the bottom of every page.
#let credit = text(size: 7pt, fill: luma(90))[Generated with OrgFin]

// The organization at the top of every page: its logo on the left, its name on
// the right.
#let typed-header(lh) = {
  let org = lh.org
  grid(
    columns: (15mm, 1fr),
    align: (left + horizon, right + horizon),
    if lh.images.logo != none { image(lh.images.logo.file, width: 14mm, height: 14mm, fit: "contain") },
    {
      set par(leading: 0.45em)
      text(size: 12pt, weight: "bold", upper(org.name))
      if org.unit != none [ \ #text(size: 9pt, upper(org.unit))]
      if org.institution != none [ \ #text(size: 9pt, upper(org.institution))]
    },
  )
}

// Applies the organization's page setup. The body always stays clear of the
// header and footer images. The credit line sits under the footer image, in the
// bottom margin. With a `label`, every page also has the organization at the top
// and its number at the bottom.
#let page-setup(letterhead, draft: false, label: none, body) = {
  let p = letterhead.page
  let img = letterhead.images
  let (width, full) = papers.at(p.paper)
  let height = if p.halfPage { full / 2 } else { full }
  let left = p.marginLeftMm * 1mm
  let right = p.marginRightMm * 1mm
  let top = p.marginTopMm * 1mm
  let bottom = p.marginBottomMm * 1mm
  let inner = width - left - right
  let banner(i) = if i == none { 0mm } else { inner * i.ratio }
  // Room for the credit line, clear of the edge that printers can't reach.
  let reserve = calc.max(0mm, 9mm - bottom)
  let gap(i) = if i == none { 0mm } else { 4mm }
  let typed = label != none and img.header == none
  let typed-height = if typed { 18mm } else { 0mm }
  let label-height = if label != none { 4mm } else { 0mm }

  set page(
    width: width,
    height: height,
    margin: (
      left: left,
      right: right,
      top: top + banner(img.header) + gap(img.header) + typed-height,
      bottom: bottom + reserve + label-height + banner(img.footer) + gap(img.footer),
    ),
    header-ascent: if typed { 4mm } else { gap(img.header) },
    footer-descent: if img.footer == none { 2mm } else { gap(img.footer) },
    header: if img.header != none {
      align(std.bottom, image(img.header.file, width: 100%))
    } else if typed {
      align(std.bottom, typed-header(letterhead))
    },
    footer: align(std.top + center, {
      if img.footer != none {
        block(spacing: 0pt, image(img.footer.file, width: 100%))
        v(1.5mm, weak: true)
      }
      if label != none {
        block(spacing: 0pt, text(size: 8pt)[Page #context counter(page).display() | #label])
        v(1.5mm, weak: true)
      }
      block(spacing: 0pt, credit)
    }),
    background: {
      if img.background != none { place(center + horizon, image(img.background.file, width: width, height: height, fit: "contain")) }
      if draft { place(center + horizon, rotate(-35deg, text(size: 110pt, fill: luma(225), weight: "bold")[DRAFT])) }
    },
  )
  set text(font: "Arimo", size: 10pt, lang: "en")
  body
}

// The organization on the left, the document's title and its facts on the
// right. An uploaded header image replaces the organization's typed lines.
#let masthead(lh, title, facts) = {
  let rule = 0.6pt
  let facts-table = table(
    columns: (auto, 1fr),
    align: (left, center),
    table.cell(colspan: 2, align: center, text(size: 12pt, weight: "bold", title)),
    ..facts,
  )
  if lh.images.header != none { return facts-table }
  let org = lh.org
  let lines = {
    if org.institution != none [#text(weight: "bold")[#upper(org.institution)] \ ]
    if org.unit != none [#text(size: 8.5pt)[#upper(org.unit)] \ ]
    text(weight: "bold", size: 9pt)[#upper(org.name)]
    if org.contact != none [ \ #text(size: 8.5pt)[#org.contact]]
  }
  grid(
    columns: (1.15fr, 1fr),
    stroke: rule,
    grid.cell(
      inset: 6pt,
      align: horizon,
      if lh.images.logo != none {
        grid(
          columns: (15mm, 1fr),
          column-gutter: 7pt,
          align: horizon,
          image(lh.images.logo.file, width: 15mm, height: 15mm, fit: "contain"), lines,
        )
      } else { lines },
    ),
    facts-table,
  )
}

// Room to sign above a printed name.
#let signature(s) = align(center)[
  #v(24pt)
  *#upper(s.name)* \
  _#(s.title)_
]
