// SPDX-License-Identifier: GPL-3.0-or-later
// Liquidation Report, as laid out before the first beta. It prints again
// only the reports that were issued with it.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let lh = d.letterhead
#let or-blank(v) = if v == none { "" } else { v }
#let rule = 0.6pt
// Reports from before these were added don't have them.
#let reimbursed = d.at("kind", default: "standard") == "reimbursement"
#let payments = d.at("payments", default: ())

#set document(title: "Liquidation Report " + d.number)
#show: page-setup.with(lh)
#set table(stroke: rule, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.5em)

#masthead(lh, "LIQUIDATION REPORT", (
  strong[LR No.], [#d.number],
  strong[Date], [#d.date],
  strong[DV No.], [#d.dvNumber],
))

#v(4pt)
#table(
  columns: (43mm, 1fr),
  [*Project / Activity:*], [#upper(d.project)],
  [*Date of Activity:*], [#or-blank(d.activity)],
  [*Purpose:*], [#d.purpose],
  [*Proponent:*], [#upper(d.payee)#if d.position != none [, #d.position]],
  [*Reference:*], [#or-blank(d.resolution)],
  [#if reimbursed [*Paid back on:*] else [*Cash released on:*]],
  [#d.releasedOn#if reimbursed [, with Reimbursement Expense Receipt No. #d.rerNumber]],
)
#if payments.len() > 0 {
  v(4pt)
  block(breakable: false, table(
    columns: (1fr, auto, auto, 30mm),
    align: (left, left, left, right),
    table.header([*PAYMENT*], [*DV NO.*], [*DATE*], [*AMOUNT*]),
    ..payments.map(p => (
      [#p.what#if p.rerNumber != none [ \ #text(size: 9pt)[RER No. #p.rerNumber]]], [#p.dvNumber], [#p.date], [#p.amount],
    )).flatten(),
    table.cell(colspan: 3, align: right)[*TOTAL RELEASED*], [*#d.released*],
  ))
}

#v(4pt)
#{
  set text(size: 9pt)
  table(
    columns: (auto, 27mm, 1fr, auto, auto, 30mm),
    align: (left, left, left, right, right, right),
    table.header([*DATE*], [*RECEIPT NO.*], [*PARTICULARS*], [*QTY*], [*UNIT COST*], [*AMOUNT*]),
    ..d.receipts.map(r => (
      [#r.date], [#or-blank(r.reference)], [#r.particulars], [#or-blank(r.quantity)], [#or-blank(r.unitCost)], [#r.amount],
    )).flatten(),
    table.cell(colspan: 5, align: right)[*TOTAL SPENT*], [*#d.spent*],
  )
}

#v(4pt)
#block(breakable: false, table(
  columns: (1fr, 34mm, 34mm, 34mm),
  align: (left, right, right, right),
  table.header([*FUND*], [*RELEASED*], [*SPENT*], [*RETURNED*]),
  ..d.funds.map(f => ([#f.fund], [#f.released], [#f.spent], [#f.returned])).flatten(),
  [*TOTAL*], [*#d.released*], [*#d.spent*], [*#d.returned*],
))
#if d.crrNumber != none [
  #v(2pt)
  Unspent cash was returned under Cash Return Receipt No. #d.crrNumber.
]

#v(4pt)
#block(breakable: false, table(
  columns: (1fr, 1fr),
  [*CERTIFIED CORRECT:*], [*SUPPORTING DOCUMENTS COMPLETE:*],
  signature(d.signatories.certified), signature(d.signatories.checked),
  [*APPROVED:*], [*NOTED:*],
  signature(d.signatories.approved), signature(d.signatories.noted),
))
