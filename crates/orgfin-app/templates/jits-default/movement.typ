// SPDX-License-Identifier: GPL-3.0-or-later
// Balance and movement of every fund for a period.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")

#set document(title: "Fund Movement Report " + d.number)
#show: page-setup.with(d.letterhead)
#set text(size: 9pt)
#set table(stroke: 0.6pt, inset: (x: 4pt, y: 4pt))

#masthead(d.letterhead, "FUND MOVEMENT REPORT", (
  strong[FM No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
))
#v(4pt)
#align(center, text(size: 9.5pt)[*For #d.from to #d.to*])
#v(-2pt)
#let t = d.total
// The heading names the currency, so that large amounts fit on one line.
#let bare(v) = v.replace("PHP ", "")
#let show-amount(v) = if v == "PHP 0.00" [-] else [#bare(v)]
#table(
  columns: (1fr, 25mm, 25mm, 25mm, 25mm, 25mm),
  align: (left, right, right, right, right, right),
  table.header([*Fund*], [*Beginning*], [*Received*], [*Spent*], [*Transfers*], [*Ending*]),
  ..d.funds.map(f => (
    [#f.name#if f.restricted [ (restricted)]], ..(f.opening, f.received, f.spent, f.transferred, f.closing).map(show-amount),
  )).flatten(),
  [*Total*], ..(t.opening, t.received, t.spent, t.transferred, t.closing).map(v => strong(bare(v))),
)
#text(size: 8.5pt)[
  Amounts are in Philippine pesos (PHP). Cash returned is already taken off what was spent. A restricted fund can be spent only by a resolution that names it.
]

#v(6pt)
#block(breakable: false, table(
  columns: (1fr, 1fr),
  [*PREPARED BY:*], [*CERTIFIED CORRECT:*],
  signature(d.signatories.prepared), signature(d.signatories.certified),
  [*APPROVED:*], [*NOTED:*],
  signature(d.signatories.approved), signature(d.signatories.noted),
))
