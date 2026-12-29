// SPDX-License-Identifier: GPL-3.0-or-later
// Everything recorded about one member, for that member.

#import "letterhead.typ": masthead, page-setup

#let d = json("data.json")

#set document(title: "Member data " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: 0.6pt, inset: (x: 4pt, y: 3.5pt))

#masthead(d.letterhead, "MEMBER DATA", (
  strong[MD No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
))

#v(6pt)
This is everything #d.letterhead.org.name has recorded in OrgFin about *#upper(d.name)*. Scans attached to other
records are not included. To correct something, ask the Treasurer.

#set text(size: 8.5pt)
#for s in d.sections [
  #block(breakable: false, sticky: true, above: 12pt, below: 5pt, text(size: 10pt, weight: "bold", s.title))
  #if s.rows.len() == 0 [Nothing is recorded.] else {
    table(
      columns: s.widths.map(w => w * 1fr),
      table.header(..s.head.map(strong)),
      ..s.rows.flatten().map(x => [#x]),
    )
  }
]
#v(8pt)
#text(size: 8pt)[
  This file holds personal information. It is meant only for the person it names, under the Data Privacy Act of 2012
  (RA 10173).
]
