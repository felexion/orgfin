// SPDX-License-Identifier: GPL-3.0-or-later
// The treasurer's report for a meeting.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let c = d.cash
#let places = c.places.filter(p => p.used)
#let bare(v) = v.replace("PHP ", "")
#let figure-of(v) = if v == "PHP 0.00" [-] else [#bare(v)]

#set document(title: "Treasurer's Report " + d.number)
#show: page-setup.with(d.letterhead)
#set text(size: 9.5pt)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 3.6pt))
#let part(title) = {
  v(5pt)
  block(sticky: true, below: 5pt, text(size: 10.5pt, weight: "bold", title))
}

#masthead(d.letterhead, "TREASURER'S REPORT", (
  strong[MR No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
  strong[Meeting], [#d.meeting],
))
#v(4pt)
#align(center)[*For #d.from to #d.to*]
#text(size: 8.5pt)[Amounts are in Philippine pesos (PHP). An amount in parentheses is below zero.]

#part[1. Cash]
#table(
  columns: (1fr, 34mm, 34mm),
  align: (left, right, right),
  table.header([*Where it is kept*], [*Beginning*], [*Ending*]),
  ..places.map(p => ([#p.name], figure-of(p.beginning), figure-of(p.ending))).flatten(),
  [*Total*], [*#bare(c.beginning)*], [*#bare(c.ending)*],
)
#if c.result == "exact" [The last count and passbook check agree with the books.] else if c.result != none [
  The last count and passbook check came to *#c.difference #c.result* against the books.
] else [Not every place was counted or checked after its last entry.]

#part[2. Collections and other income]
#table(
  columns: (1fr, 34mm),
  align: (left, right),
  ..c.receipts.map(r => ([#r.name], figure-of(r.amount))).flatten(),
  ..if c.receipts.len() == 0 { (table.cell(colspan: 2)[Nothing was received.],) },
  [*Total*], [*#bare(c.received)*],
)

#part[3. Spending]
#let paid = c.projects + c.others
#table(
  columns: (1fr, 34mm),
  align: (left, right),
  ..paid.map(r => ([#r.name], figure-of(r.amount))).flatten(),
  ..if paid.len() == 0 { (table.cell(colspan: 2)[Nothing was paid.],) },
  [*Total, less the cash returned*], [*#bare(c.paid)*],
)

#part[4. Funds]
#let funds = d.funds.funds.filter(f => (f.opening, f.received, f.spent, f.closing).any(v => v != "PHP 0.00"))
#table(
  columns: (1fr, 28mm, 28mm, 28mm, 28mm),
  align: (left, right, right, right, right),
  table.header([*Fund*], [*Beginning*], [*Received*], [*Spent*], [*Ending*]),
  ..funds.map(f => (
    [#f.name#if f.restricted [ (restricted)]],
    figure-of(f.opening), figure-of(f.received), figure-of(f.spent), figure-of(f.closing),
  )).flatten(),
  [*Total*], ..("opening", "received", "spent", "closing").map(k => strong(bare(d.funds.total.at(k)))),
)
#if funds.len() < d.funds.funds.len() { text(size: 8.5pt)[Funds that held nothing are left out.] }

#if d.budgets.rows.len() > 0 {
  part[5. Budget against actual, up to #d.to]
  let kinds = ("budget", "released", "returned", "liquidated", "left")
  set text(size: 9pt)
  table(
    columns: (1fr, 25mm, 25mm, 25mm, 25mm, 25mm),
    inset: (x: 4pt, y: 3.6pt),
    align: (left, right, right, right, right, right),
    table.header([*Project*], [*Budget*], [*Released*], [*Returned*], [*Liquidated*], [*Not spent*]),
    ..d.budgets.rows.map(b => (
      [#b.name#if d.plan and b.added [ (added later)]#if b.over [ *(overspent)*]],
      ..kinds.map(k => figure-of(b.at(k))),
    )).flatten(),
    [*Total*], ..kinds.map(k => strong(bare(d.budgets.total.at(k)))),
  )
} else { part[5. Budget against actual]; [No project has a budget yet.] }

#part[6. Open expenses, as of #d.asOf]
#if d.open.len() == 0 [Every expense is finished.] else {
  table(
    columns: (1fr, 46mm, 27mm, 52mm),
    align: (left, left, right, left),
    table.header([*Project*], [*DV No.*], [*Amount*], [*What it waits for*]),
    ..d.open.map(x => (
      [#x.project],
      [#if x.number != none { x.number } else [None yet]],
      [#bare(x.amount)],
      [#x.stage#if x.due != none [, due #x.due]#if x.overdue [ *(overdue)*]],
    )).flatten(),
  )
}

#part[7. Unpaid promissory notes, as of #d.asOf]
#if d.notes.len() == 0 [No promissory note is unpaid.] else {
  table(
    columns: (1fr, 18mm, 32mm, 24mm, 32mm),
    align: (left, right, right, right, right),
    table.header([*For*], [*Notes*], [*Amount*], [*Overdue*], [*Overdue amount*]),
    ..d.notes.map(n => (
      if n.kind == "fee" [Department fees] else [Fines],
      [#n.count], [#bare(n.amount)], [#n.overdue], figure-of(n.overdueAmount),
    )).flatten(),
  )
}

#v(6pt)
#block(breakable: false, table(
  columns: (1fr, 1fr),
  [*PREPARED BY:*], [*CERTIFIED CORRECT:*],
  signature(d.signatories.prepared), signature(d.signatories.certified),
  [*APPROVED:*], [*NOTED:*],
  signature(d.signatories.approved), signature(d.signatories.noted),
))
