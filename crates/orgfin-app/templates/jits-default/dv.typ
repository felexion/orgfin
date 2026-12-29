// SPDX-License-Identifier: GPL-3.0-or-later
// Disbursement Voucher.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let lh = d.letterhead
#let or-blank(v) = if v == none { "" } else { v }
#let rule = 0.6pt
// Vouchers from before OrgFin 0.3.0 don't say what kind they are.
#let kind = d.at("kind", default: "standard")

#set document(title: "Disbursement Voucher " + d.number)
#show: page-setup.with(lh, draft: d.draft)
#set table(stroke: rule, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.5em)

#masthead(lh, "DISBURSEMENT VOUCHER", (
  strong[DV No.], [#d.number],
  strong[Date], [#d.date],
  strong[Fund Source], [#d.fundSource],
))

#v(4pt)
#table(
  columns: (43mm, 1fr),
  [*Payee* _(To be paid to)_*:*], [#upper(d.payee)],
  [*Position:*], [#or-blank(d.position)],
  [*Purpose / Particulars:*], [#d.purpose],
  [*Project / Activity:*], [#upper(d.project)],
  [*Reference:*], [#d.reference],
)

#v(4pt)
#{
  // Blank rows keep the familiar look of the form, but never push a short
  // voucher onto a second page.
  let filler = if lh.page.halfPage { 0 } else { calc.max(0, 7 - d.lines.len() - d.shares.len()) }
  table(
    columns: (21mm, 1fr, 38mm),
    align: (center, left, right),
    table.header([*ITEM NO.*], [*PARTICULARS*], [*AMOUNT*]),
    ..d.lines.enumerate().map(((i, l)) => ([#(i + 1)], [#l.particulars], [#l.amount])).flatten(),
    ..range(filler).map(_ => ([#sym.zws], [], [])).flatten(),
    table.cell(colspan: 2, align: right)[*TOTAL AMOUNT*], [*#d.total*],
  )
}

#v(4pt)
#table(
  columns: (1fr, 38mm, 38mm),
  align: (left, right, right),
  table.header([*FUND CHARGED*], [*SHARE*], [*BALANCE AFTER*]),
  ..d.shares.map(s => ([#s.fund], [#s.amount], [#s.after])).flatten(),
)

#v(4pt)
#block(breakable: false, table(
  columns: (1fr, 1fr, 1fr),
  [*AMOUNT IN WORDS*], table.cell(colspan: 2)[#d.words],
  [*PREPARED BY:*], [*RECOMMENDING APPROVAL:*], [*APPROVED BY:*],
  signature(d.signatories.prepared),
  signature(d.signatories.recommending),
  signature(d.signatories.approved),
))

#v(8pt)
#let fill-in(label) = (label, box(width: 100%, height: 1em, stroke: (bottom: rule)))
#block(breakable: false, grid(
  columns: (1fr, 1.2fr),
  column-gutter: 8mm,
  [
    *RECEIVED BY:*
    #v(16pt)
    #line(length: 100%, stroke: rule)
    #v(-6pt)
    #align(center)[#text(size: 9pt)[#upper(d.payee) \ (signature over printed name)]]
    #v(-2pt)
    #grid(
      columns: (auto, 1fr),
      column-gutter: 4pt,
      row-gutter: 8pt,
      ..fill-in[Date Received:],
      ..fill-in[Amount Received:],
    )
  ],
  rect(width: 100%, stroke: rule, inset: 7pt)[
    *TO BE ACCOMPLISHED BY THE TREASURER:*
    #v(2pt)
    #grid(
      columns: (auto, 1fr),
      column-gutter: 6pt,
      row-gutter: 9pt,
      ..fill-in[Date of Cash Release:],
      ..fill-in[Withdrawal Slip No.:],
      ..fill-in[Cash Released:],
    )
  ],
))

#v(8pt)
#align(center, text(size: 9pt, if kind == "reimbursement" [
  This disbursement pays back expenses that the payee already paid. The original receipts are attached.
] else if kind == "supplemental" [
  This disbursement pays back what the payee spent above an earlier release. The original receipts are with
  the liquidation report of that release.
] else [
  This disbursement is subject to liquidation. All original receipts must be submitted to the Treasurer
  not later than #d.receiptDueDays days after the activity.
]))
