// SPDX-License-Identifier: GPL-3.0-or-later
// Everyone who still owes something, for the President or for following up.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")

#set document(title: d.title + " " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: 0.6pt, inset: (x: 4pt, y: 3.5pt))

#masthead(d.letterhead, upper(d.title), (
  strong[OB No.], [#d.number],
  strong[As of], [#d.date],
  strong[Semester], [#d.semester],
))
#v(6pt)
#set text(size: 8.5pt)
#table(
  columns: (auto, auto, 1fr, auto, 1.3fr, auto, auto),
  align: (right, left, left, left, left, left, right),
  table.header([*No.*], [*Student ID*], [*Name*], [*Course and year*], [*What is owed*], [*Promised date*], [*Amount*]),
  ..d.rows.enumerate().map(((i, r)) => (
    [#(i + 1)], [#r.studentId], [#r.name], [#(r.course, r.year).filter(x => x != "").join(", ")], [#r.what], [#r.due],
    [#r.amount],
  )).flatten(),
  table.cell(colspan: 6, align: right)[*Total*], [*#d.owed*],
)
#set text(size: 10pt)
#v(8pt)
#block(breakable: false)[
  #grid(
    columns: (1fr, 1fr),
    column-gutter: 12mm,
    [*PREPARED BY:* #signature(d.treasurer)],
    [*NOTED BY:* #signature(d.president)],
  )
  #v(8pt)
  #text(size: 8pt)[
    This list holds personal information. Use it only to collect what is owed, and keep it under the Data Privacy Act
    of 2012 (RA 10173).
  ]
]
