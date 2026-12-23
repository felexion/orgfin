// SPDX-License-Identifier: GPL-3.0-or-later
// Cash Return Receipt: unspent cash that came back from an expense.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let rule = 0.6pt

#set document(title: "Cash Return Receipt " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: rule, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.5em)

#masthead(d.letterhead, "CASH RETURN RECEIPT", (
  strong[CRR No.], [#d.number],
  strong[Date], [#d.date],
  strong[DV No.], [#d.dvNumber],
))

#v(4pt)
#table(
  columns: (43mm, 1fr),
  [*Returned by:*], [#upper(d.payee)],
  [*Project / Activity:*], [#upper(d.project)],
  [*Cash released:*], [#d.released],
  [*Spent, per receipts:*], [#d.spent],
  [*Cash returned:*], [*#d.returned*],
  [*Amount in words:*], [#d.words],
)

#v(4pt)
#table(
  columns: (1fr, 38mm),
  align: (left, right),
  table.header([*RETURNED TO FUND*], [*AMOUNT*]),
  ..d.funds.map(f => ([#f.fund], [#f.returned])).flatten(),
)

#v(4pt)
#block(breakable: false, table(
  columns: (1fr, 1fr),
  [*RELEASED BY:*], [*RECEIVED BY:*],
  signature(d.signatories.released), signature(d.signatories.received),
))
