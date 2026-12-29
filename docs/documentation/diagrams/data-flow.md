---
title: "Data flow diagrams: context, level 0 and level 1"
description: "The context diagram, level 0 and level 1 data flow diagrams of OrgFin, a treasurer's app for student organizations."
pageClass: diagrams
aside: false
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Data flow diagrams

A data flow diagram shows what information goes in, what is done with it, where it is kept and what comes out. It does not show the order of the steps. For that, see the [activity diagrams](/documentation/diagrams/activities).

There are three levels, each one looking closer:

1. The **context diagram** shows OrgFin as a single process, with everyone around it.
2. **Level 0** opens it into eight processes and the places where data is kept.
3. **Level 1** opens each of those processes.

| Shape | Meaning |
| --- | --- |
| Box with square corners | A person or system outside OrgFin |
| Numbered oval | A process: something OrgFin does |
| Cylinder, `D1` to `D8` | A data store: where records are kept |
| Arrow | Information that moves, named by its label |

The Treasurer types in everything. Where the information really comes from someone else, such as a member who pays, the arrow starts at that person.

## Context diagram

```mermaid
flowchart LR
    member["Member"]
    payee["Payee"]
    body["Student body"]
    bank["Bank"]
    treasurer["Treasurer"]
    signers["President, Auditor<br/>and Adviser"]
    secretary["Secretary General"]
    github["GitHub"]
    orgfin(["0<br/>OrgFin"])
    member -->|"details, payments, attendance"| orgfin
    orgfin -->|"notes, clearances, own data"| member
    payee -->|"receipts, unspent cash"| orgfin
    orgfin -->|"vouchers, receipts to sign"| payee
    body -->|"adopted plan, resolutions, reports"| orgfin
    orgfin -->|"plan, statements, reports"| body
    bank -->|"slips, passbook balance"| orgfin
    treasurer -->|"settings, counts, sign-in, passphrase"| orgfin
    orgfin -->|"balances, reminders, backups"| treasurer
    orgfin -->|"papers to sign, audit packet, recovery sheet"| signers
    signers -->|"signatures, names"| orgfin
    orgfin -->|"member list"| secretary
    orgfin -->|"question about the newest version"| github
    github -->|"version, signed update"| orgfin
```

GitHub is the only one reached over the internet. It never receives anything about the organization or its members.

## Level 0

The eight processes are drawn in two pictures. They share the same data stores.

| Store | What it holds |
| --- | --- |
| `D1` Organization | The organization, school years, semesters, officers, funds, places, fees, courses and settings |
| `D2` Members | Members, enrollments, sessions, booklet receipts, events, fines and promissory notes |
| `D3` Budgets | The development plan, projects, resolutions and allocations |
| `D4` Expenses | Expenses, their receipts and petty cash vouchers |
| `D5` Journal | Every movement of money |
| `D6` Documents | Numbered papers and attached files |
| `D7` Checks | Cash counts, passbook checks, receipt booklets, meetings and the closing of each semester |
| `D8` Backups | Encrypted copies of all the others |

### Money that comes in and goes out

```mermaid
flowchart TB
    treasurer["Treasurer"]
    member["Member"]
    body["Student body"]
    payee["Payee"]
    signers["President, Auditor<br/>and Adviser"]
    p1(["1<br/>Set up the books"])
    p2(["2<br/>Collect"])
    p3(["3<br/>Plan and budget"])
    p4(["4<br/>Spend and liquidate"])
    d1[("D1 Organization")]
    d2[("D2 Members")]
    d3[("D3 Budgets")]
    d4[("D4 Expenses")]
    d5[("D5 Journal")]
    d6[("D6 Documents")]
    treasurer -->|"officers, funds, fees, opening balances"| p1
    p1 -->|"settings"| d1
    p1 -->|"opening entry"| d5
    member -->|"details, payments, attendance"| p2
    p2 -->|"notes, clearances"| member
    d1 -->|"fees and funds"| p2
    p2 <-->|"enrollments, fines, notes, receipts"| d2
    p2 -->|"collections and income"| d5
    p2 -->|"numbered papers"| d6
    body -->|"adopted plan, resolutions"| p3
    d1 -->|"funds"| p3
    d5 -->|"fund balances"| p3
    p3 <-->|"projects and budgets"| d3
    p3 -->|"printed plan, signed resolutions"| d6
    payee -->|"receipts, unspent cash"| p4
    p4 -->|"cash, vouchers to sign"| payee
    signers -->|"signatures"| p4
    body -->|"adopted reports"| p4
    d3 -->|"resolution and budget"| p4
    p4 -->|"leftover budget"| d3
    p4 <-->|"lines, shares, receipts"| d4
    d5 -->|"fund balances"| p4
    p4 -->|"withdrawals, releases, returns"| d5
    p4 -->|"DV, LR and other papers"| d6
```

### Keeping, checking and reporting

```mermaid
flowchart TB
    bank["Bank"]
    treasurer["Treasurer"]
    signers["Officers and<br/>student body"]
    github["GitHub"]
    p5(["5<br/>Move and check cash"])
    p6(["6<br/>Report"])
    p7(["7<br/>Close and turn over"])
    p8(["8<br/>Protect and update"])
    d1[("D1 Organization")]
    d2[("D2 Members")]
    d3[("D3 Budgets")]
    d4[("D4 Expenses")]
    d5[("D5 Journal")]
    d6[("D6 Documents")]
    d7[("D7 Checks")]
    d8[("D8 Backups")]
    bank -->|"slips, passbook balance"| p5
    treasurer -->|"counted cash, booklets"| p5
    d5 -->|"expected balance"| p5
    p5 -->|"deposits, interest, charges"| d5
    p5 -->|"counts and checks"| d7
    d2 -->|"unpaid notes, members"| p6
    d3 -->|"budgets"| p6
    d4 -->|"open expenses"| p6
    d5 -->|"entries and balances"| p6
    d7 -->|"last counts, meetings"| p6
    p6 <-->|"statements, papers of a resolution"| d6
    p6 -->|"statements, reports, reminders"| signers
    treasurer -->|"final count, next semester"| p7
    d4 -->|"open expenses"| p7
    d2 -->|"what members owe"| p7
    d5 -->|"balances"| p7
    p7 -->|"new semester, officers"| d1
    p7 -->|"closing entry"| d5
    p7 -->|"Turnover Report"| d6
    p7 -->|"final count"| d7
    p7 -->|"copy before closing"| d8
    treasurer -->|"passphrase"| p8
    p8 -->|"recovery sheet"| signers
    p8 <-->|"encrypted copy"| d8
    p8 -->|"question"| github
    github -->|"version, signed update"| p8
```

Process 8 reads and restores all of `D1` to `D7`. Those arrows are left out of the picture. So is `D1` where a process only reads names from it.

## Level 1

### 1. Set up the books

```mermaid
flowchart TB
    treasurer["Treasurer"]
    p11(["1.1<br/>Create the sign-in"])
    p12(["1.2<br/>Record the organization"])
    p13(["1.3<br/>Set the fees"])
    p14(["1.4<br/>Enter opening balances"])
    login[("Sign-in file")]
    d1[("D1 Organization")]
    d5[("D5 Journal")]
    treasurer -->|"username, password"| p11
    p11 -->|"username, password hash"| login
    treasurer -->|"officers, courses, dates, funds, places"| p12
    p12 --> d1
    treasurer -->|"fee items and their funds"| p13
    d1 -->|"funds"| p13
    p13 -->|"fee schedule"| d1
    treasurer -->|"real cash and bank balances"| p14
    d1 -->|"funds and places"| p14
    p14 -->|"opening entry"| d5
```

### 2. Collect

```mermaid
flowchart TB
    member["Member"]
    treasurer["Treasurer"]
    p21(["2.1<br/>Run the session"])
    p22(["2.2<br/>Enroll and collect fees"])
    p23(["2.3<br/>Record attendance"])
    p24(["2.4<br/>Collect fines"])
    p25(["2.5<br/>Write and collect notes"])
    p26(["2.6<br/>Record other income"])
    p27(["2.7<br/>Clear a member"])
    d1[("D1 Organization")]
    d2[("D2 Members")]
    d5[("D5 Journal")]
    d6[("D6 Documents")]
    treasurer -->|"day, starting cash, final count"| p21
    p21 -->|"session"| d2
    d5 -->|"cash collected"| p21
    p21 -->|"Summary of Collection"| d6
    member -->|"details, payment"| p22
    d1 -->|"fee schedule"| p22
    p22 -->|"enrollment, receipt"| d2
    p22 -->|"payment split by fund"| d5
    member -->|"sign-in and sign-out"| p23
    p23 -->|"missed events"| d2
    d2 -->|"unpaid fines"| p24
    member -->|"payment"| p24
    p24 -->|"receipt, waiver"| d2
    p24 -->|"payment"| d5
    member -->|"promise, later payment"| p25
    p25 <-->|"what is owed, note"| d2
    p25 -->|"payment"| d5
    p25 -->|"PN, PNF"| d6
    treasurer -->|"category, amount, funds"| p26
    p26 -->|"income"| d5
    d2 -->|"what is owed"| p27
    p27 -->|"clearance, statement of account"| d6
    p27 -->|"clearance"| member
```

### 3. Plan and budget

```mermaid
flowchart TB
    body["Student body"]
    p31(["3.1<br/>Write the plan"])
    p32(["3.2<br/>Adopt or reopen the plan"])
    p33(["3.3<br/>Record a resolution"])
    p34(["3.4<br/>Set or return a budget"])
    p35(["3.5<br/>Compare budget with actual"])
    treasurer["Treasurer"]
    d1[("D1 Organization")]
    d3[("D3 Budgets")]
    d5[("D5 Journal")]
    d6[("D6 Documents")]
    treasurer -->|"projects, lines, funds"| p31
    d1 -->|"contingency, funds"| p31
    p31 -->|"planned projects"| d3
    body -->|"approval, date"| p32
    d3 -->|"plan"| p32
    d5 -->|"fund balances"| p32
    p32 -->|"budget entry"| d3
    p32 -->|"printed plan"| d6
    body -->|"number, date, title"| p33
    p33 -->|"resolution, restricted funds"| d3
    p33 -->|"signed copy"| d6
    treasurer -->|"project, fund, amount"| p34
    d3 -->|"resolution"| p34
    p34 -->|"budget entry"| d3
    d3 -->|"budgets"| p35
    d5 -->|"released and returned"| p35
    p35 -->|"what is not spent"| treasurer
```

### 4. Spend and liquidate

```mermaid
flowchart TB
    payee["Payee"]
    treasurer["Treasurer"]
    signers["President and Adviser"]
    auditor["Auditor"]
    body["Student body"]
    p41(["4.1<br/>Prepare the expense"])
    p42(["4.2<br/>Check and issue the DV"])
    p43(["4.3<br/>Withdraw and release"])
    p44(["4.4<br/>Record receipts and returns"])
    p45(["4.5<br/>Report and close"])
    p46(["4.6<br/>Run petty cash"])
    d3[("D3 Budgets")]
    d4[("D4 Expenses")]
    d5[("D5 Journal")]
    d6[("D6 Documents")]
    treasurer -->|"payee, lines, fund shares"| p41
    d3 -->|"project, resolution"| p41
    p41 -->|"expense"| d4
    d4 -->|"lines and shares"| p42
    d5 -->|"fund balances"| p42
    p42 -->|"DV"| d6
    signers -->|"signatures"| p43
    d4 -->|"signed DV"| p43
    p43 -->|"withdrawal, release"| d5
    p43 -->|"cash"| payee
    payee -->|"receipts, unspent cash"| p44
    p44 -->|"receipt lines"| d4
    p44 -->|"cash return"| d5
    p44 -->|"CRR, AR"| d6
    d4 -->|"receipts"| p45
    auditor -->|"checked receipts"| p45
    body -->|"adoption"| p45
    p45 -->|"liquidation report"| d6
    p45 -->|"leftover budget"| d3
    d3 -->|"petty cash budget"| p46
    payee -->|"small purchase"| p46
    p46 -->|"refill, voucher"| d5
    p46 -->|"voucher and lines"| d4
    p46 -->|"PCV"| d6
```

### 5. Move and check cash

```mermaid
flowchart TB
    bank["Bank"]
    treasurer["Treasurer"]
    p51(["5.1<br/>Deposit or withdraw"])
    p52(["5.2<br/>Record interest, tax and charges"])
    p53(["5.3<br/>Count the cash"])
    p54(["5.4<br/>Check the passbook"])
    p55(["5.5<br/>Follow the receipt booklets"])
    d2[("D2 Members")]
    d5[("D5 Journal")]
    d7[("D7 Checks")]
    bank -->|"slip"| p51
    p51 -->|"transfer between places"| d5
    bank -->|"passbook lines"| p52
    p52 -->|"bank entry"| d5
    treasurer -->|"bills and coins"| p53
    d5 -->|"expected cash"| p53
    p53 -->|"count, difference, reason"| d7
    bank -->|"passbook balance"| p54
    d5 -->|"expected balance, entries"| p54
    p54 -->|"check, entries not shown yet"| d7
    treasurer -->|"first and last number"| p55
    d2 -->|"numbers used"| p55
    p55 -->|"booklet"| d7
    p55 -->|"skipped numbers, next number"| treasurer
```

### 6. Report

```mermaid
flowchart TB
    d2[("D2 Members")]
    d3[("D3 Budgets")]
    d4[("D4 Expenses")]
    d5[("D5 Journal")]
    d7[("D7 Checks")]
    p61(["6.1<br/>Make a statement"])
    p62(["6.2<br/>Make the Treasurer's Report"])
    p63(["6.3<br/>Build an audit packet"])
    p64(["6.4<br/>Show reminders and deadlines"])
    p65(["6.5<br/>Export the member list"])
    d6[("D6 Documents")]
    body["Student body"]
    auditor["Auditor"]
    treasurer["Treasurer"]
    secretary["Secretary General"]
    d5 -->|"entries of the period"| p61
    d7 -->|"last counts"| p61
    p61 -->|"SCF, FM"| d6
    p61 -->|"statement"| body
    d5 -->|"totals"| p62
    d3 -->|"budgets"| p62
    d4 -->|"open expenses"| p62
    d2 -->|"total of unpaid notes"| p62
    p62 -->|"report"| d6
    p62 -->|"report"| body
    d6 -->|"papers and files of a resolution"| p63
    p63 -->|"one PDF"| auditor
    d2 & d4 & d7 -->|"due dates, meetings"| p64
    p64 -->|"reminders, calendar file"| treasurer
    d2 -->|"confirmed members"| p65
    p65 -->|"numbered list"| d6
    p65 -->|"list without amounts"| secretary
```

### 7. Close and turn over

```mermaid
flowchart TB
    treasurer["Treasurer"]
    p71(["7.1<br/>Check what is not finished"])
    p72(["7.2<br/>Count one last time"])
    p73(["7.3<br/>Back up"])
    p74(["7.4<br/>Issue the Turnover Report"])
    p75(["7.5<br/>Open the next semester"])
    p76(["7.6<br/>Move the balances"])
    d1[("D1 Organization")]
    d2[("D2 Members")]
    d4[("D4 Expenses")]
    d5[("D5 Journal")]
    d6[("D6 Documents")]
    d7[("D7 Checks")]
    d8[("D8 Backups")]
    d4 -->|"open expenses"| p71
    d2 -->|"open session"| p71
    p71 -->|"what to finish"| treasurer
    treasurer -->|"counted cash"| p72
    d5 -->|"expected cash"| p72
    p72 -->|"final count"| d7
    p73 -->|"copy before closing"| d8
    d5 -->|"balances"| p74
    d2 -->|"what members owe, in total"| p74
    p74 -->|"Turnover Report"| d6
    treasurer -->|"dates, fees, new officers"| p75
    p75 -->|"semester, funds, fees"| d1
    d5 -->|"balance of each fund"| p76
    p76 -->|"closing entry"| d5
    p76 -->|"who closed it and when"| d7
```

Process 7.4 happens only when new officers take over.

### 8. Protect and update

```mermaid
flowchart TB
    treasurer["Treasurer"]
    adviser["Adviser"]
    github["GitHub"]
    p81(["8.1<br/>Set the passphrase"])
    p82(["8.2<br/>Back up"])
    p83(["8.3<br/>Restore"])
    p84(["8.4<br/>Look for an update"])
    p85(["8.5<br/>Install it"])
    vault[("Credential store")]
    books[("D1 to D7<br/>the books")]
    d8[("D8 Backups")]
    treasurer -->|"passphrase"| p81
    p81 -->|"passphrase"| vault
    p81 -->|"recovery sheet"| adviser
    vault -->|"passphrase"| p82
    books -->|"checked copy"| p82
    p82 -->|"encrypted file"| d8
    d8 -->|"encrypted file"| p83
    treasurer -->|"passphrase of that backup"| p83
    p83 -->|"replaces"| books
    p84 -->|"question"| github
    github -->|"version, what changed"| p84
    p84 -->|"newer version"| p85
    github -->|"signed file"| p85
    p85 -->|"asks for a backup first"| p82
```
