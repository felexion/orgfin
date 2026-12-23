// SPDX-License-Identifier: GPL-3.0-or-later
// Summary of Collection of one enrollment session.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let blank = [None]

#set document(title: "Summary of Collection " + d.number)
#show: page-setup.with(d.letterhead)
#set text(size: 9.5pt)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 3.5pt))

#masthead(d.letterhead, "SUMMARY OF COLLECTION", (
  strong[SOC No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
))
#v(5pt)
#table(
  columns: (32mm, 1fr, 32mm, 1fr),
  [*Session:*], [#d.session], [*Held on:*], [#d.heldOn],
  [*Receipts used:*], [#if d.receiptRange == none { blank } else { d.receiptRange }],
  [*Students paid:*], [#d.students],
  [*Spoiled:*], [#if d.spoiled == "" { blank } else { d.spoiled }],
  [*Skipped:*], [#if d.skipped == "" { blank } else { d.skipped }],
)

#for s in d.schedules {
  v(5pt)
  strong(s.title)
  v(-2pt)
  table(
    columns: (1fr, 24mm, 34mm, 34mm),
    align: (left, right, right, right),
    table.header([*Payment*], [*Receipts*], [*Amount each*], [*Total*]),
    ..if s.lines.len() == 0 { (table.cell(colspan: 4)[Nothing was collected.],) } else {
      s.lines.map(l => ([#l.label], [#l.receipts], [#l.amount], [#l.total])).flatten()
    },
    [*Total*], [*#s.receipts*], [], [*#s.total*],
  )
}

#v(5pt)
#block(breakable: false, grid(
  columns: (1fr, 1fr),
  column-gutter: 6mm,
  {
    strong[Schedule 3. Cash count]
    v(-2pt)
    if d.pieces.len() == 0 {
      table(columns: 1fr, [Counted as one total, not by bill and coin.])
    } else {
      table(
        columns: (1fr, auto, 1fr),
        align: right,
        table.header([*Bill or coin*], [*Pieces*], [*Total*]),
        ..d.pieces.map(p => ([#p.denomination], [#p.pieces], [#p.total])).flatten(),
        table.cell(colspan: 2)[*Total*], [*#d.counted*],
      )
    }
  },
  {
    strong[Schedule 4. Cash in the box]
    v(-2pt)
    table(
      columns: (1fr, auto),
      align: (left, right),
      [Starting cash for change], [#d.opening],
      [Collected], [#d.collected],
      [*Expected cash*], [*#d.expected*],
      [*Cash counted*], [*#d.counted*],
      ..if d.result == "exact" { ([*Over or short*], [*Exact*]) } else { ([*Cash #d.result*], [*#d.difference*]) },
    )
  },
))

#v(8pt)
#block(breakable: false)[
  #let people = d.collectors.map(n => signature((name: n, title: "Collecting officer")))
  #table(
    columns: (1fr, 1fr),
    table.cell(colspan: 2)[*COLLECTED BY:*],
    ..people,
    ..if calc.odd(people.len()) { ([],) },
    table.cell(colspan: 2)[*NOTED BY:*],
    table.cell(colspan: 2, signature(d.noted)),
  )
]
