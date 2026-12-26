// SPDX-License-Identifier: GPL-3.0-or-later
// The audit packet of a resolution: a first page that lists what is inside,
// then every paper and scan, each page as it is on record.

#import "letterhead.typ": credit, masthead, page-setup, papers

#let d = json("data.json")
#let name = [Resolution No. #d.number, s. #d.year]

#set document(title: "Audit packet, Resolution No. " + d.number)

#let cover = {
  show: page-setup.with(d.letterhead)
  set table(stroke: 0.6pt, inset: (x: 5pt, y: 4.5pt))
  masthead(d.letterhead, "AUDIT PACKET", (
    strong[Resolution], [No. #d.number, s. #d.year],
    strong[Adopted], [#d.adopted],
    strong[Put together], [#d.made],
  ))
  v(4pt)
  let fact(label, value) = if value == none { () } else { (strong(label), [#value]) }
  table(
    columns: (38mm, 1fr),
    ..fact("Title", d.title),
    ..fact("Sponsor", d.sponsor),
    ..fact("Project", d.project),
    ..fact("Payee", d.payee),
    ..fact("Amount of the DV", if d.released == none { d.amount }),
    ..fact("Released", d.released),
    ..fact("Spent, by receipts", d.spent),
  )
  if d.budgets.len() > 0 {
    v(2pt)
    table(
      columns: (1fr, 1fr, 32mm),
      align: (left, left, right),
      table.header([*Budget set by this resolution*], [*Fund*], [*Amount*]),
      ..d.budgets.map(b => ([#b.project], [#b.fund], [#b.amount])).flatten(),
    )
  }
  v(2pt)
  table(
    columns: (10mm, 58mm, 1fr, 16mm),
    align: (right, left, left, right),
    table.header([*No.*], [*Paper*], [*Number or file*], [*Page*]),
    ..d.parts.enumerate().map(((n, p)) => (
      [#(n + 1)], [#p.what], [#p.name],
      context counter(page).at(label("part-" + str(n))).first(),
    )).flatten(),
    ..if d.parts.len() == 0 { (table.cell(colspan: 4)[Nothing is on record yet.],) },
  )
  let points(title, items) = if items.len() > 0 {
    v(2pt)
    block(breakable: false)[*#title*#list(..items.map(i => [#i]))]
  }
  points("Not in this packet", d.missing)
  points("Could not be bound here. Ask for these files separately.", d.unreadable)
  points("Notes", d.notes)
}
#cover

#let (width, height) = papers.at(d.letterhead.page.paper)
// The scan is made a little smaller, so that nothing covers it.
#let sheet(part, scan, first) = context {
  let size = measure(scan())
  let wide = size.width > size.height
  page(
    width: if wide { height } else { width },
    height: if wide { width } else { height },
    margin: (x: 6mm, top: 6mm, bottom: 13mm),
    header: none,
    background: none,
    footer-descent: 2mm,
    footer: align(top, text(size: 7pt, fill: luma(60), grid(
      columns: (1fr, auto),
      column-gutter: 5mm,
      [#name. #part.what: #part.name. #credit],
      [Page #counter(page).display() of #counter(page).final().first()],
    ))),
    {
      if first != none { place([#metadata(none)#first]) }
      align(center + horizon, scan(width: 100%, height: 100%, fit: "contain"))
    },
  )
}
#for (n, p) in d.parts.enumerate() {
  for i in range(if p.pages == none { 1 } else { p.pages }) {
    let mark = if i == 0 { label("part-" + str(n)) }
    sheet(p, if p.pages == none { image.with(p.file) } else { image.with(p.file, page: i + 1) }, mark)
  }
}
