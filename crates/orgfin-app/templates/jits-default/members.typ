// SPDX-License-Identifier: GPL-3.0-or-later
// Membership list for the Secretary General.

#import "letterhead.typ": page-setup

#let d = json("data.json")
#let lh = d.letterhead
#let rule = 0.6pt

#set document(title: "Membership list " + d.number)
#show: page-setup.with(lh)
#set table(stroke: rule, inset: (x: 4pt, y: 3.5pt))

#if lh.images.header == none {
  let org = lh.org
  let lines = {
    if org.institution != none [#strong(upper(org.institution)) \ ]
    if org.unit != none [#text(size: 8.5pt)[#upper(org.unit)] \ ]
    text(weight: "bold", size: 9pt)[#upper(org.name)]
    if org.contact != none [ \ #text(size: 8.5pt)[#org.contact]]
  }
  if lh.images.logo != none {
    grid(
      columns: (15mm, 1fr),
      column-gutter: 7pt,
      align: horizon,
      image(lh.images.logo.file, width: 15mm, height: 15mm, fit: "contain"), lines,
    )
  } else { lines }
  v(6pt)
}

#align(center)[
  #text(size: 12pt, weight: "bold")[MEMBERSHIP LIST] \
  No. #d.number \
  #d.semester \
  #d.scope
]
#v(4pt)

#set text(size: 8.5pt)
#table(
  columns: (auto, auto, 1fr, auto, auto, auto, auto, auto),
  align: (right, left, left, left, left, left, left, left),
  table.header([*No.*], [*Student ID*], [*Name*], [*Course and track*], [*Year*], [*Enrolled*], [*Receipt no.*], [*Status*]),
  ..d.rows.enumerate().map(((i, r)) => (
    [#(i + 1)], [#r.studentId], [#r.name], [#(r.course, r.track).filter(x => x != "").join(", ")], [#r.year],
    [#r.enrolledOn], [#r.receipts], [#r.status],
  )).flatten(),
)

#set text(size: 10pt)
#v(6pt)
#block(breakable: false)[
  #let counts(what, list) = table(
    columns: (auto, auto, auto, auto),
    align: (left, right, right, right),
    [*#what*], [*Paid in full*], [*Partly paid*], [*Total*],
    ..list.map(((name, full, partial)) => ([#name], [#full], [#partial], [#(full + partial)])).flatten(),
    [*Total*],
    [*#list.map(s => s.at(1)).sum()*],
    [*#list.map(s => s.at(2)).sum()*],
    [*#d.rows.len()*],
  )
  #set text(size: 9pt)
  #if d.courses.len() == 0 { counts("Year level", d.summary) } else {
    grid(
      columns: 2,
      column-gutter: 8mm,
      counts("Year level", d.summary), counts("Course", d.courses),
    )
  }

  #v(10pt)
  #let sign(label, name, title) = [
    *#label*
    #v(26pt)
    #align(center)[
      #if name == "" { box(width: 85%, line(length: 100%, stroke: rule)) } else [*#upper(name)*] \
      _#(title)_
    ]
  ]
  #grid(
    columns: (1fr, 1fr),
    column-gutter: 12mm,
    sign("PREPARED BY:", d.treasurer.name, d.treasurer.title),
    sign("RECEIVED AND CONFIRMED BY:", "", "Secretary General, signature over printed name"),
  )
  #v(10pt)
  #text(size: 8pt)[
    Prepared #d.date. Every student listed is a confirmed member, paid in full or in part. This list holds personal information. Use it only to confirm membership, and keep it
    under the Data Privacy Act of 2012 (RA 10173).
  ]
]
