// SPDX-License-Identifier: GPL-3.0-or-later
// Promissory Note, for fees or for fines: one copy for the organization and
// one for the student, on the same page.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let rule = 0.6pt

#set document(title: "Promissory Note " + d.number)
#show: page-setup.with(d.letterhead)
#set text(size: 9pt)
#set table(stroke: rule, inset: (x: 5pt, y: 3.5pt))
#set par(leading: 0.55em, justify: false)

#let who = (d.year, d.at("course", default: none), d.track).filter(x => x != none).join(", ")

#let copy(label) = block(breakable: false, width: 100%)[
  #masthead(d.letterhead, "PROMISSORY NOTE", (
    strong[PN No.], [#d.number],
    strong[Date], [#d.date],
    strong[Semester], [#d.semester],
  ))
  #v(4pt)
  I, *#upper(d.name)*#if d.studentId != none [ (#d.studentId)]#if who != "" [, #who], promise to pay
  *#d.letterhead.org.name* the amount of *#d.words* (*#d.amount*) for #d.purpose, in full and in one payment,
  on or before *#d.due*.

  #table(
    columns: (1fr, 34mm),
    align: (left, right),
    ..d.facts.map(((what, amount)) => ([#what], [#amount])).flatten(),
    [*Promised*], [*#d.amount*],
  )
  *Reason:* #d.reason. #d.explanation
  #if d.documentsVerified [ _Supporting documents were checked._]

  A payment after the promised date is still accepted, and goes to the organization's fund for overdue notes. No
  other promissory note of this kind is given until this one is paid.
  #table(
    columns: (1fr, 1fr, 1fr),
    [*PROMISED BY:*], [*RECEIVED BY:*], [*APPROVED BY:*],
    signature((name: d.name, title: "Student")), signature(d.received), signature(d.approved),
  )
  #text(size: 7.5pt, fill: luma(90))[#label]
]

#copy[Organization's copy]
#v(1fr)
#line(length: 100%, stroke: (thickness: 0.5pt, dash: "dashed"))
#v(1fr)
#copy[Student's copy]
