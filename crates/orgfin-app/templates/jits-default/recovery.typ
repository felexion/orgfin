// SPDX-License-Identifier: GPL-3.0-or-later
// Recovery sheet: the backup passphrase, for the Adviser to keep sealed.

#import "letterhead.typ": credit

#let d = json("data.json")

#set document(title: "OrgFin recovery sheet")
#set page(paper: "a4", margin: 25mm, footer: align(center, credit))
#set text(font: "Arimo", size: 11pt, lang: "en")
#set par(leading: 0.7em, spacing: 1.2em)

#text(size: 20pt, weight: "bold")[OrgFin recovery sheet]

*#d.org* \
Printed #d.date

Every OrgFin backup of this organization is locked with the passphrase below. Whoever holds a backup file and this
sheet can restore the books on another computer.

#block(width: 100%, stroke: 1pt, inset: 14pt, align(center, text(size: 17pt, weight: "bold", tracking: 0.5pt)[#d.passphrase]))

*If this passphrase is lost, the backups can't be opened by anyone, including the makers of OrgFin.*

== What to do with this sheet
+ Print it and check that the passphrase reads clearly.
+ Seal it in an envelope and give it to the Adviser.
+ Delete the PDF file. Don't keep it beside the backups, and don't send it in a chat.

== To restore the books
+ Install OrgFin on the computer.
+ Choose *Restore from a backup* and pick the newest file ending in .orgfin.
+ Type the passphrase exactly as printed: capital letters, digits and dashes.
+ Check the fund balances against the last report before entering anything new.

A new passphrase replaces this sheet for new backups only. Backups made before the change still open with this one.
