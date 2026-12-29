// SPDX-License-Identifier: GPL-3.0-or-later
// Petty Cash Voucher.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let or-blank(v) = if v == none { "" } else { v }
#let rule = 0.6pt

#set document(title: "Petty Cash Voucher " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: rule, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.5em)

#masthead(d.letterhead, "PETTY CASH VOUCHER", (
  strong[PCV No.], [#d.number],
  strong[Date], [#d.date],
  strong[Fund], [#d.fund],
))

#v(4pt)
#table(
  columns: (43mm, 1fr),
  [*Paid to:*], [#upper(d.payee)],
  [*Purpose:*], [#d.purpose],
)

#v(4pt)
#table(
  columns: (1fr, 42mm, 38mm),
  align: (left, left, right),
  table.header([*PARTICULARS*], [*RECEIPT NO.*], [*AMOUNT*]),
  ..d.lines.map(l => ([#l.particulars], [#or-blank(l.reference)], [#l.amount])).flatten(),
  table.cell(colspan: 2, align: right)[*TOTAL*], [*#d.total*],
  [*AMOUNT IN WORDS*], table.cell(colspan: 2)[#d.words],
)

#v(4pt)
#block(breakable: false, table(
  columns: (1fr, 1fr, 1fr),
  [*PREPARED BY:*], [*APPROVED BY:*], [*RECEIVED BY:*],
  signature(d.signatories.prepared), signature(d.signatories.approved), signature(d.signatories.received),
))

#v(6pt)
#align(center, text(size: 9pt)[Attach the original receipts to this voucher.])
