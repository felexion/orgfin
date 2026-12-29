// SPDX-License-Identifier: GPL-3.0-or-later
// Acknowledgement Receipt: signed by a vendor who can't issue an official
// receipt.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let rule = 0.6pt

#set document(title: "Acknowledgement Receipt " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: rule, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.5em)

#masthead(d.letterhead, "ACKNOWLEDGEMENT RECEIPT", (
  strong[AR No.], [#d.number],
  strong[Date], [#d.date],
  strong[Amount], [#d.amount],
))

#v(4pt)
#table(
  columns: (43mm, 1fr),
  [*Received by:*], [#upper(d.vendor)],
  [*Received from:*], [#upper(d.letterhead.org.name), through #upper(d.signatories.paid.name)],
  [*Payment for:*], [#d.particulars],
  [*Bought on:*], [#d.boughtOn],
  [*Project / Activity:*], [#upper(d.project)],
  ..if d.source != none { ([*Voucher No.:*], [#d.source]) },
  [*Amount in words:*], [#d.words],
)

#v(4pt)
#block(breakable: false)[
  I received the amount above in full. I can't issue an official receipt for it.

  #v(2pt)
  #table(
    columns: (1fr, 1fr),
    [*RECEIVED BY:*], [*PAID BY:*],
    signature(d.signatories.received), signature(d.signatories.paid),
  )
]
