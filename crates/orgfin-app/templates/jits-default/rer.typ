// SPDX-License-Identifier: GPL-3.0-or-later
// Reimbursement Expense Receipt: signed by someone who paid first and is paid
// back.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let or-blank(v) = if v == none { "" } else { v }
#let rule = 0.6pt

#set document(title: "Reimbursement Expense Receipt " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: rule, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.5em)

#masthead(d.letterhead, "REIMBURSEMENT EXPENSE RECEIPT", (
  strong[RER No.], [#d.number],
  strong[Date], [#d.date],
  strong[DV No.], [#d.dvNumber],
))

#v(4pt)
#table(
  columns: (43mm, 1fr),
  [*Paid back to:*], [#upper(d.payee)#if d.position != none [, #d.position]],
  [*Project / Activity:*], [#upper(d.project)],
  [*Purpose:*], [#d.purpose],
  [*Reference:*], [#or-blank(d.resolution)],
)

#v(4pt)
#if d.over != none {
  table(
    columns: (1fr, 38mm),
    align: (left, right),
    table.header([*PAID BY THE PAYEE ABOVE THE RELEASE*], [*AMOUNT*]),
    [Spent, by the receipts], [#d.over.spent],
    [Less: already released, starting with DV No. #d.over.dvNumber], [#d.over.released],
    table.cell(align: right)[*AMOUNT PAID BACK*], [*#d.total*],
  )
} else {
  table(
    columns: (auto, 36mm, 1fr, 34mm),
    align: (left, left, left, right),
    table.header([*DATE*], [*RECEIPT NO.*], [*PAID BY THE PAYEE FOR*], [*AMOUNT*]),
    ..d.receipts.map(r => ([#r.date], [#or-blank(r.reference)], [#r.particulars], [#r.amount])).flatten(),
    table.cell(colspan: 3, align: right)[*AMOUNT PAID BACK*], [*#d.total*],
  )
}

#v(4pt)
#if d.at("fromRelease", default: false) [
  Paid from the cash released under DV No. #d.dvNumber.
] else {
  table(
    columns: (1fr, 38mm),
    align: (left, right),
    table.header([*FUND CHARGED*], [*AMOUNT*]),
    ..d.funds.map(f => ([#f.fund], [#f.amount])).flatten(),
  )
}

#v(4pt)
#block(breakable: false)[
  I received #d.words (#d.total) as full payment for the expenses above, which I paid with my own money.

  #v(2pt)
  #table(
    columns: (1fr, 1fr),
    [*RECEIVED BY:*], [*PAID BY:*],
    signature(d.signatories.received), signature(d.signatories.paid),
  )
]
