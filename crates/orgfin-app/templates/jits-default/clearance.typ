// SPDX-License-Identifier: GPL-3.0-or-later
// Financial Clearance: a member who owes nothing.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")

#set document(title: "Financial Clearance " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 4.5pt))
#set par(leading: 0.75em)

#masthead(d.letterhead, "FINANCIAL CLEARANCE", (
  strong[FC No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
))

#v(14pt)
To whom it may concern:

#let who = (
  if d.studentId != none [student ID #d.studentId],
  d.year,
  d.at("course", default: none),
  d.track,
).filter(x => x != none)
This certifies that *#upper(d.name)*#if who.len() > 0 [, #who.join(", "),]
has no unpaid fee, fine or promissory note with *#d.letterhead.org.name* as of #d.date.

This clearance covers only the financial records of the organization, and only up to its date.

#v(16pt)
#grid(
  columns: (1fr, 1fr),
  [],
  [*CERTIFIED BY:* #signature(d.treasurer)],
)
