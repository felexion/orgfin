// SPDX-License-Identifier: GPL-3.0-or-later
// Liquidation Report. Its expenses are under the lines of the budget, and what
// one receipt has under a line is one numbered entry.

#import "letterhead.typ": page-setup

#let d = json("data.json")
#let or-blank(v) = if v == none { "" } else { v }
#let rule = 0.6pt

#set document(title: "Liquidation Report " + d.number)
#show: page-setup.with(d.letterhead, label: "Liquidation Report")
#set table(stroke: rule, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.5em)

#v(4pt)
#align(center, text(size: 12pt, weight: "bold")[LIQUIDATION REPORT])

#v(4pt)
#table(
  columns: (52mm, 1fr),
  [*Project/Event/Activity Title*], [#d.project],
  [*Proponent/s*], d.proponents.join(linebreak()),
  [*Date of Implementation*], [#or-blank(d.activity)],
  [*Resolution Number*], [#or-blank(d.resolution)],
  [*Liquidation Date*], [#d.date],
  [*Liquidation Reference No.*], [#d.number],
)

#v(4pt)
#table(
  columns: (1fr, auto, auto, 34mm),
  align: (left, left, left, right),
  table.header(
    table.cell(colspan: 4, align: center)[*CASH INFLOWS*],
    [*SOURCE OF FUND*], [*DATE*], [*REFERENCE*], [*AMOUNT*],
  ),
  ..d.inflows.map(i => ([#i.fund], [#or-blank(i.date)], [DV No. #or-blank(i.reference)], [#i.amount])).flatten(),
  table.cell(colspan: 3, align: right)[*TOTAL CASH RECEIVED*], [*#d.released*],
)

// Lines between the items of one entry stay on the right of its shared cells.
#let entry(e) = {
  let n = e.items.len()
  let shared(body) = table.cell(rowspan: n, align: center + horizon, body)
  let cells = ()
  for (i, item) in e.items.enumerate() {
    if i == 0 { cells.push(shared[*#e.number*]) }
    cells.push([#item.particulars])
    if i == 0 {
      cells.push(shared[#e.date])
      cells.push(shared[#if e.reference == none [-] else [#e.reference]])
    }
    cells.push([#or-blank(item.quantity)])
    cells.push([#or-blank(item.unitCost)])
    cells.push([#item.amount])
  }
  cells
}

#v(4pt)
#{
  set text(size: 9pt)
  table(
    columns: (9mm, 1fr, 18mm, 34mm, auto, 22mm, 28mm),
    align: (center, left, center, center, right, right, right),
    table.header(
      table.cell(colspan: 7, align: center, text(size: 10pt)[*CASH OUTFLOWS*]),
      [*No.*], [*PARTICULARS*], [*DATE*], [*REF.*], [*QTY*], [*UNIT COST \ (PHP)*], [*AMOUNT \ (PHP)*],
    ),
    ..d.groups.map(g => (
      if g.heading != none { (table.cell(colspan: 7, align: left, breakable: false)[*#g.heading*],) } else { () }
      + g.entries.map(entry).flatten()
    )).flatten(),
    table.cell(colspan: 6, align: right)[*TOTAL EXPENSES*], [*#d.spent*],
    ..d.paidBack.map(p => (
      table.cell(colspan: 3, align: left)[*Doc No.* #p.number],
      table.cell(colspan: 3, align: right)[*CASH REIMBURSEMENT*], [*#p.amount*],
    )).flatten(),
    table.cell(colspan: 3, align: left)[#if d.crrNumber != none [*Doc No.* #d.crrNumber]],
    table.cell(colspan: 3, align: right)[*CASH RETURN*], [*#d.returned*],
  )
}

// With one fund, the totals above say it all.
#if d.funds.len() > 1 {
  v(4pt)
  block(breakable: false, table(
    columns: (1fr, 34mm, 34mm, 34mm),
    align: (left, right, right, right),
    table.header([*FUND*], [*RELEASED*], [*SPENT*], [*RETURNED*]),
    ..d.funds.map(f => ([#f.fund], [#f.released], [#f.spent], [#f.returned])).flatten(),
  ))
}

#let signs(label, s) = [
  #text(size: 9pt, label)
  #v(26pt)
  #align(center)[
    *#upper(s.name)* \
    #s.title
    #v(8pt)
    Date Signed: #box(width: 34mm, stroke: (bottom: rule))
  ]
]

#v(10pt)
#block(breakable: false)[
  #align(center, text(size: 11pt, weight: "bold")[CERTIFICATION])
  #v(4pt)
  #par(justify: true, first-line-indent: (amount: 10mm, all: true))[I hereby certify that the information provided in *#d.shortCode Liquidation Report No. #d.number* is true, correct, and complete and that all expenses listed were incurred solely for the purposes stated. I understand that any willful falsification of statements or misrepresentation is punishable by law.]
  #v(8pt)
  #grid(
    columns: (1fr, 1fr),
    column-gutter: 4mm,
    row-gutter: 18pt,
    signs([Certified supporting documents complete and proper:], d.signatories.checked),
    signs([Certified correct:], d.signatories.certified),
    signs([Approved by:], d.signatories.approved),
    signs([Noted by:], d.signatories.noted),
  )
]
