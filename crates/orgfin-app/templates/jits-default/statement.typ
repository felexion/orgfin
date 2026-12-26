// SPDX-License-Identifier: GPL-3.0-or-later
// Statement of Account: everything one member still owes.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")

#set document(title: "Statement of Account " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 4.5pt))

#masthead(d.letterhead, "STATEMENT OF ACCOUNT", (
  strong[SA No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
))

#v(6pt)
#table(
  columns: (32mm, 1fr),
  [*Name:*], [#upper(d.name)],
  [*Student ID:*], [#d.studentId],
  [*Year and course:*], [#(d.year, d.at("course", default: none), d.track).filter(x => x != none).join(", ")],
)
#v(6pt)
#table(
  columns: (1fr, auto, auto, 30mm),
  align: (left, left, left, right),
  table.header([*What is owed*], [*Since*], [*Promised date*], [*Amount*]),
  ..d.debts.map(r => ([#r.what], [#r.since], [#r.due], [#r.amount])).flatten(),
  table.cell(colspan: 3, align: right)[*Total*], [*#d.owed*],
)

#v(6pt)
Please settle this with the Treasurer. A Financial Clearance can be given once everything here is paid.

#v(12pt)
#grid(
  columns: (1fr, 1fr),
  [],
  [*PREPARED BY:* #signature(d.treasurer)],
)
