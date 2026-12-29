// SPDX-License-Identifier: GPL-3.0-or-later
// Statement of Cash Flows, with the entries behind every row as notes.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let tab = h(5mm)
#let places = d.places.filter(p => p.used or p.checked != none)
#let what = (bank: "Cash in bank", cash_on_hand: "Cash on hand", petty_cash: "Petty cash")
#let called(p, end) = {
  let kind = what.at(p.kind) + end
  if lower(p.name) == lower(what.at(p.kind)) [#kind] else [#kind (#p.name)]
}

#set document(title: "Statement of Cash Flows " + d.number)
#show: page-setup.with(d.letterhead)
#set text(size: 9.5pt)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 3.6pt))

#masthead(d.letterhead, "STATEMENT OF CASH FLOWS", (
  strong[SCF No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
))
#v(4pt)
#align(center)[*For #d.from to #d.to*]
#v(-2pt)

#let row(r) = ([#tab#r.name], [#r.note], [#r.amount], [])
#let head(body) = (table.cell(colspan: 4, body),)
#let none-yet(rows, body) = if rows.len() == 0 { ([#tab#body], [], [], []) } else { rows.map(row).flatten() }

#table(
  columns: (1fr, 14mm, 34mm, 34mm),
  align: (left, center, right, right),
  table.header([*Particulars*], [*Note*], [*Amount*], [*Total*]),
  ..places.map(p => (called(p, ", beginning"), [], [#p.beginning], [])).flatten(),
  [*Total cash balance, beginning*], [], [], [*#d.beginning*],
  ..head[*Add: cash receipts*],
  ..none-yet(d.receipts)[Nothing was received.],
  [*Total cash receipts*], [], [], [*#d.received*],
  ..head[*Less: cash payments*],
  ..none-yet(d.projects)[Nothing was paid for a project.],
  ..if d.others.len() > 0 { head[*Other expenses*] },
  ..d.others.map(row).flatten(),
  [*Total cash payments*], [], [], [*#d.paid*],
  [*Ending cash balance per book*], [], [], [*#d.ending*],
)

#v(3pt)
#block(breakable: false, table(
  columns: (1fr, 34mm, 34mm),
  align: (left, right, right),
  table.cell(colspan: 3)[*Reconciliation with the actual cash*],
  ..places.map(p => {
    let name = called(p, if p.kind == "bank" { " per passbook" } else { ", counted" })
    if p.checked == none { ([#name], [Not checked], []) } else {
      (
        [#name, #p.checked.date],
        [#p.checked.found],
        [],
        ..if p.checked.pending != none { ([#tab In the books, not in the passbook yet], [#p.checked.pending], []) },
      )
    }
  }).flatten(),
  ..if d.actual == none {
    (table.cell(colspan: 3)[Every place must be checked after its last entry before cash over or short can be told.],)
  } else {
    (
      [*Actual ending balance*], [], [*#d.actual*],
      [Less: ending cash balance per book], [], [#d.ending],
      ..if d.result == "exact" { ([*Cash over or short*], [], [*Exact*]) } else { ([*Cash #d.result*], [], [*#d.difference*]) },
    )
  },
  ..places
    .filter(p => p.checked != none and p.checked.note != none)
    .map(p => table.cell(colspan: 3)[#p.name: #p.checked.note]),
))

#v(6pt)
#block(breakable: false, table(
  columns: (1fr, 1fr),
  [*PREPARED BY:*], [*CERTIFIED CORRECT:*],
  signature(d.signatories.prepared), signature(d.signatories.certified),
  [*APPROVED:*], [*NOTED:*],
  signature(d.signatories.approved), signature(d.signatories.noted),
))

#let noted = d.receipts + d.projects + d.others
#if noted.len() > 0 {
  pagebreak()
  align(center, text(size: 12pt)[*NOTES TO THE STATEMENT OF CASH FLOWS*])
  align(center)[#d.number, #d.from to #d.to]
  set text(size: 9pt)
  for r in noted {
    v(4pt)
    block(sticky: true)[*Note #r.note. #r.name*]
    v(-3pt)
    table(
      columns: (35mm, 49mm, 1fr, 29mm),
      align: (left, left, left, right),
      table.header([*Date*], [*Reference*], [*Particulars*], [*Amount*]),
      ..r.items.map(i => (
        [#i.date], [#if i.reference != none { i.reference }], [#i.particulars], [#i.amount],
      )).flatten(),
      table.cell(colspan: 3, align: right)[*Total*], [*#r.amount*],
    )
  }
}
