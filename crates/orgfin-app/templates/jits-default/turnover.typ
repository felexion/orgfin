// SPDX-License-Identifier: GPL-3.0-or-later
// What the outgoing officers turn over to the next ones.

#import "letterhead.typ": masthead, page-setup, signature

#let d = json("data.json")
#let bare(v) = v.replace("PHP ", "")

#set document(title: "Turnover Report " + d.number)
#show: page-setup.with(d.letterhead, draft: d.draft)
#set text(size: 9.5pt)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 3.6pt))
#let part(title) = {
  v(5pt)
  block(sticky: true, below: 5pt, text(size: 10.5pt, weight: "bold", title))
}

#masthead(d.letterhead, "TURNOVER REPORT", (
  strong[TR No.], [#d.number],
  strong[Date], [#d.date],
  strong[Semester], [#d.semester],
))
#v(4pt)
The outgoing officers turn over the money and records below, as they stand on #d.date. Amounts are in Philippine pesos (PHP).

#part[1. Officers]
#table(
  columns: (1fr, 1.4fr, 1.4fr),
  table.header([*Position*], [*Outgoing*], [*Incoming*]),
  ..d.officers.map(o => (
    [#o.title],
    if o.old == "" [None] else [#o.old],
    if o.new == "" [Not named yet] else [#o.new],
  )).flatten(),
)

#part[2. Where the money is]
#table(
  columns: (1fr, 32mm, 32mm, 58mm),
  align: (left, right, right, left),
  table.header([*Place*], [*In the books*], [*Found*], [*Last count or passbook check*]),
  ..d.places.map(p => (
    [#p.name],
    [#bare(p.books)],
    if p.found == none [-] else [#bare(p.found)],
    if p.found == none [Not #if p.bank [compared with the passbook] else [counted] since the last entry] else [
      #p.date.#if p.pending != none [ #p.pending is not in the passbook yet.]#if p.difference != none [ *#p.difference.*]#if p.note != none [ #p.note]
    ],
  )).flatten(),
  [*Total*], [*#bare(d.total)*], [], [],
)

#part[3. Whose money it is]
#table(
  columns: (1fr, 34mm),
  align: (left, right),
  table.header([*Fund*], [*Balance*]),
  ..d.funds.map(f => ([#f.name], [#bare(f.amount)])).flatten(),
  ..if d.funds.len() == 0 { (table.cell(colspan: 2)[Every fund is empty.],) },
  [*Total*], [*#bare(d.total)*],
)
#text(size: 8.5pt)[All of it becomes Funds from the Previous Administration. The incoming officers can spend it only by a resolution that names that fund.]

#part[4. Expenses not finished]
#if d.open.len() == 0 [None. Every release is liquidated and its report is adopted.] else {
  table(
    columns: (1fr, 46mm, 27mm, 52mm),
    align: (left, left, right, left),
    table.header([*Project*], [*DV No.*], [*Amount*], [*Where it stands*]),
    ..d.open.map(x => (
      [#x.project],
      if x.number != none [#x.number] else [None yet],
      [#bare(x.amount)],
      [#upper(x.stage.first())#x.stage.slice(1)],
    )).flatten(),
  )
}

#part[5. What members still owe]
#table(
  columns: (1fr, 20mm, 24mm, 34mm),
  align: (left, right, right, right),
  table.header([*For*], [*Count*], [*Overdue*], [*Amount*]),
  ..d.owed.map(o => ([#o.what], [#o.count], [#if o.overdue == 0 [-] else [#o.overdue]], if o.count == 0 [-] else [#bare(o.amount)])).flatten(),
  [*Total*], [], [], [*#bare(d.allOwed)*],
)
#text(size: 8.5pt)[The incoming officers collect these. The names are in the books, and are left out of this report.]

#part[6. Receipt booklets]
#if d.booklets.len() == 0 [No booklet is listed in the books.] else {
  table(
    columns: (1fr, 18mm, 20mm, 22mm, 30mm, 40mm),
    align: (left, right, right, right, left, left),
    table.header([*Booklet*], [*Used*], [*Spoiled*], [*Left*], [*Next number*], [*Skipped numbers*]),
    ..d.booklets.map(b => (
      [#b.first to #b.last], [#b.used], [#b.spoiled], [#b.left],
      if b.next == none [Finished] else [#b.next],
      if b.gaps.len() == 0 [None] else [#b.gaps.join(", ")],
    )).flatten(),
  )
}

// Nobody signs a page that says nothing else.
#block(breakable: false, {
  part[7. Received with this report]
  let box-of(what) = [#box(width: 9pt, height: 9pt, stroke: 0.6pt, baseline: 1pt) #h(3pt) #what]
  grid(
    columns: (1fr, 1fr),
    row-gutter: 7pt,
    box-of[Cash in the amount found above], box-of[Passbook and bank papers],
    box-of[Receipt booklets, used and unused], box-of[Signed resolutions, vouchers and reports],
    box-of[Backup file of the books], box-of[Backup passphrase, on its recovery sheet],
  )
  v(8pt)
  table(
    columns: (1fr, 1fr),
    [*TURNED OVER BY:*], [*RECEIVED BY:*],
    signature(d.signatories.from), signature(d.signatories.to),
    [*CERTIFIED CORRECT:*], [*NOTED:*],
    signature(d.signatories.certified), signature(d.signatories.noted),
  )
})
