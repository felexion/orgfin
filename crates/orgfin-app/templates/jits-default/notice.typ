// SPDX-License-Identifier: GPL-3.0-or-later
// Privacy notice that the organization gives to its members.
// The wording has a version, NOTICE_VERSION in privacy.rs.

#import "letterhead.typ": masthead, page-setup

#let d = json("data.json")
#let org = d.letterhead.org.name

#set document(title: "Privacy notice " + d.number)
#show: page-setup.with(d.letterhead)
#set table(stroke: 0.6pt, inset: (x: 5pt, y: 4.5pt))
#set text(size: 9.5pt)
#set par(leading: 0.6em, spacing: 0.75em)
#show heading: it => block(above: 9pt, below: 4pt, text(size: 10pt, it.body))
#set list(spacing: 0.55em)

#masthead(d.letterhead, "PRIVACY NOTICE", (
  strong[MPN No.], [#d.number],
  strong[Date], [#d.date],
  strong[Wording], [Version #d.version],
))

#v(4pt)
#org keeps records about you to collect and account for your membership. This notice says what is kept and what you
can ask for under the Data Privacy Act of 2012 (RA 10173).

= What we record
- Your name, student ID, year level, course and track
- Your fees, payments and booklet receipt numbers
- Your attendance at events, and any fines
- Any promissory note you sign, with the reason and explanation you give
- The clearances and statements of account made for you

= Why we record it
To confirm that you are a member, collect fees and fines, follow up what is unpaid, clear you, and report the
organization's money to its officers, its auditor and its members. We don't use it for anything else.

= Who sees it
The Treasurer and the officers who help at the enrollment table use the records. The Secretary General gets a list of
members that says who paid in full or in part, without amounts. The President, the Auditor and the Adviser see what
they need to sign or check. We don't sell your details or give them to anyone else unless the law requires it.

= Where it is kept, and for how long
The records are on the Treasurer's computer, in a program called OrgFin, and in its encrypted backups. The makers of
OrgFin receive none of them.

#if d.years == 0 [
  We keep your details until your last semester or last record with us ends.
] else [
  We keep your details for #d.years #if d.years == 1 [year] else [years] after your last semester or last record with us.
]
After that, your name, student ID and explanations can be removed from the books. We don't remove them while you still
owe something. *Some things stay:* the amounts, dates and receipt numbers, your year level and course for each
semester without your name, papers already printed, scans that name you, reasons that officers typed when they
corrected an entry or waived a fine, and backups made before the removal, until those are deleted.

= What you can ask for
- To see what is recorded about you, and to get a copy of it
- To have mistakes corrected
- To object, or to have details removed or blocked when there is no longer a reason to keep them
- To complain to the National Privacy Commission (privacy.gov.ph), and to claim damages if your rights are violated

= Who to ask
#d.contact

#v(6pt)
#block(breakable: false)[
  *I have read this notice.*
  #table(
    columns: (1.6fr, 1.2fr, 0.8fr),
    rows: (30pt),
    align: top + left,
    text(size: 8pt)[Name], text(size: 8pt)[Signature], text(size: 8pt)[Date],
  )
]
