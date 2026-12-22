// SPDX-License-Identifier: GPL-3.0-or-later
// Paper, margins and letterhead images, shared by every document.

#let papers = (
  a4: (210mm, 297mm),
  letter: (8.5in, 11in),
  long: (8.5in, 13in),
)

// Applies the organization's page setup. The body always stays clear of the
// header and footer images.
#let page-setup(letterhead, draft: false, body) = {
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
  let gap(i) = if i == none { 0mm } else { 4mm }

  set page(
    width: width,
    height: height,
    margin: (
      left: left,
      right: right,
      top: top + banner(img.header) + gap(img.header),
      bottom: bottom + banner(img.footer) + gap(img.footer),
    ),
    header-ascent: gap(img.header),
    footer-descent: gap(img.footer),
    header: if img.header != none { align(std.bottom, image(img.header.file, width: 100%)) },
    footer: if img.footer != none { align(std.top, image(img.footer.file, width: 100%)) },
    background: {
      if img.background != none { place(center + horizon, image(img.background.file, width: width, height: height, fit: "contain")) }
      if draft { place(center + horizon, rotate(-35deg, text(size: 110pt, fill: luma(225), weight: "bold")[DRAFT])) }
    },
  )
  set text(font: "Arimo", size: 10pt, lang: "en")
  body
}
