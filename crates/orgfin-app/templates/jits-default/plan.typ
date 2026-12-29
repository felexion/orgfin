// SPDX-License-Identifier: GPL-3.0-or-later
// The semester's development plan: projects by committee with their budgets
// and funds, the enrollment fees behind them, and the lines of each budget.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")

#set document(title: "Development Plan " + d.number)
#show: page-setup.with(d.letterhead, draft: d.draft)
#set text(size: 9.5pt)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 4pt))

#masthead(d.letterhead, "DEVELOPMENT PLAN", (
  strong[DP No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
  strong[Adopted], if d.adopted == none [Not yet] else [#d.adopted#if d.resolution != none [, Resolution No. #d.resolution]],
))
#v(4pt)

#let several = d.groups.len() > 1 or d.groups.first().name != none
#let sources(i) = i.funds.map(f => if f.amount == none [#f.name] else [#f.name: #box(f.amount)]).join(linebreak())
#table(
  columns: (1fr, 38mm, 52mm, 30mm),
  align: (left, left, left, right),
  table.header([*Project or activity*], [*Date*], [*Fund*], [*Budget*]),
  ..d.groups.map(g => (
    ..if several { (table.cell(colspan: 4)[*#if g.name == none [Other expenses] else [#g.name]*],) },
    ..g.items.map(i => ([#i.name], [#if i.days != none { i.days }], [#sources(i)], [#i.total])).flatten(),
    ..if several { (table.cell(colspan: 3, align: right)[Subtotal], [*#g.total*]) },
  )).flatten(),
  table.cell(colspan: 3, align: right)[*Total*], [*#d.total*],
)

#v(3pt)
#grid(
  columns: (1fr, 1fr),
  column-gutter: 5mm,
  table(
    columns: (1fr, 30mm),
    align: (left, right),
    table.header(table.cell(colspan: 2, align: left)[*Charged to each fund*]),
    ..d.funds.map(f => ([#f.name], [#f.amount])).flatten(),
    [*Total*], [*#d.total*],
  ),
  if d.fees.len() > 0 {
    table(
      columns: (1fr, 1fr, 26mm),
      align: (left, left, right),
      table.header(table.cell(colspan: 3, align: left)[*Enrollment fees of each member*]),
      ..d.fees.map(f => ([#f.item#if f.optional [ (optional)]], [#f.fund], [#f.amount])).flatten(),
      table.cell(colspan: 2)[*Total, without optional fees*], [*#d.required*],
    )
  },
)
#text(size: 8.5pt)[Each project still needs its own resolution before its budget is released.]

#v(6pt)
#block(breakable: false, table(
  columns: (1fr, 1fr),
  [*PREPARED BY:*], [*CERTIFIED CORRECT:*],
  signature(d.signatories.prepared), signature(d.signatories.certified),
  [*APPROVED:*], [*NOTED:*],
  signature(d.signatories.approved), signature(d.signatories.noted),
))

#let detailed = d.groups.map(g => g.items).flatten().filter(i => i.lines.len() > 0)
#if detailed.len() > 0 {
  pagebreak()
  align(center, text(size: 12pt)[*BUDGET OF EACH PROJECT*])
  align(center)[#d.number]
  set text(size: 9pt)
  for i in detailed {
    v(4pt)
    block(sticky: true)[*#i.name*]
    v(-3pt)
    table(
      columns: (1fr, 32mm),
      align: (left, right),
      ..i.lines.map(l => ([#l.particulars], [#l.amount])).flatten(),
      ..if i.contingency != none { ([Contingency], [#i.contingency]) },
      [*Total*], [*#i.total*],
    )
  }
}
