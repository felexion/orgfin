---
title: "Use case diagrams"
description: "Use case diagrams of OrgFin: what the treasurer does with the app, and how officers, members and the adviser take part."
pageClass: diagrams
aside: false
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Use case diagrams

A use case is one thing that a person wants to get done. The box is OrgFin, the ovals are the use cases, and the lines show who takes part.

**Only the Treasurer's side uses the program.** There is one sign-in, shared by the Treasurer and the Associate Treasurer. The other people take part on paper or in person: they sign, pay, receive or decide. They are joined by a dotted line.

A dotted arrow marked *includes* means that the first use case always does the second one too. One marked *extends* means that the second case is sometimes added to it.

## The people

| Person | What they do with OrgFin's papers |
| --- | --- |
| Treasurer | Runs OrgFin, holds the cash and signs |
| Associate Treasurer | Does the same work with the same sign-in, often at the enrollment table |
| President | Signs vouchers, reports and statements |
| Adviser | Signs vouchers and reports, and keeps the sealed recovery sheet |
| Auditor | Checks receipts, and signs liquidation reports and statements |
| Secretary General | Receives the member list |
| Member | Pays fees and fines, signs notes, and may ask for their data |
| Payee | Receives cash and gives back receipts |
| Student body | Adopts plans, resolutions and liquidation reports at a meeting |

## Collecting

```mermaid
flowchart LR
    treasurer["Treasurer or<br/>Associate Treasurer"]
    subgraph orgfin["OrgFin"]
        session(["Run an enrollment session"])
        pay(["Record an enrollment payment"])
        count(["Count the cash box"])
        event(["Record attendance at an event"])
        fines(["Collect or waive fines"])
        note(["Write a promissory note"])
        paynote(["Collect a promissory note"])
        clear(["Issue a clearance or statement of account"])
        income(["Record other income"])
        list(["Export the member list"])
        data(["Give or remove a member's data"])
    end
    member["Member"]
    secretary["Secretary General"]
    treasurer --- session & event & fines & note & paynote & clear & income & list & data
    session -.->|"includes"| pay
    session -.->|"includes"| count
    note -.->|"extends"| pay
    note -.->|"extends"| fines
    pay -.- member
    fines -.- member
    note -.- member
    paynote -.- member
    clear -.- member
    data -.- member
    list -.- secretary
```

## Planning and spending

```mermaid
flowchart LR
    treasurer["Treasurer or<br/>Associate Treasurer"]
    subgraph orgfin["OrgFin"]
        plan(["Write and adopt the development plan"])
        resolution(["Record a resolution"])
        budget(["Set a budget"])
        expense(["Prepare an expense"])
        dv(["Issue a Disbursement Voucher"])
        check(["Check the funds"])
        release(["Release the cash"])
        payback(["Pay back someone who already paid"])
        petty(["Issue a petty cash voucher"])
        liquidate(["Liquidate an expense"])
        extra(["Pay for spending above the release"])
        packet(["Make an audit packet"])
    end
    body["Student body"]
    signers["President and Adviser"]
    auditor["Auditor"]
    payee["Payee"]
    treasurer --- plan & resolution & budget & expense & dv & release & petty & liquidate & packet
    dv -.->|"includes"| check
    release -.->|"includes"| check
    payback -.->|"extends"| expense
    extra -.->|"extends"| liquidate
    plan -.- body
    resolution -.- body
    liquidate -.- body
    dv -.- signers
    liquidate -.- signers
    liquidate -.- auditor
    packet -.- auditor
    release -.- payee
    petty -.- payee
```

## Checking, reporting and handing over

```mermaid
flowchart LR
    treasurer["Treasurer or<br/>Associate Treasurer"]
    subgraph orgfin["OrgFin"]
        move(["Deposit or withdraw"])
        switch(["Move to another bank"])
        cash(["Count the cash"])
        passbook(["Check the passbook"])
        bank(["Record interest, tax or a charge"])
        statement(["Make a statement"])
        report(["Make the Treasurer's Report"])
        calendar(["See the deadlines"])
        close(["End the semester"])
        turnover(["Turn over to new officers"])
        backup(["Back up the books"])
        restore(["Restore a backup"])
        update(["Install an update"])
    end
    signers["President, Auditor<br/>and Adviser"]
    new["New Treasurer"]
    github["GitHub"]
    treasurer --- move & switch & cash & passbook & bank & statement & report & calendar & close & backup & restore & update
    switch -.->|"includes"| move
    turnover -.->|"extends"| close
    close -.->|"includes"| cash
    close -.->|"includes"| backup
    restore -.->|"includes"| backup
    update -.->|"includes"| backup
    statement -.- signers
    report -.- signers
    turnover -.- signers
    turnover -.- new
    update -.- github
```

Setting up the organization, the fees and the paper is done once, or when something changes. It is left out of the pictures. So is signing in, which comes before everything else.

## A use case in detail

This is the use case with the most checks, written out in full.

| Issue a Disbursement Voucher | |
| --- | --- |
| Who | The Treasurer. The President and the Adviser sign the paper afterwards |
| Before | The expense has budget lines, a payee and a resolution |
| Steps | 1. The Treasurer opens the expense and clicks **Issue the DV**.<br>2. The Treasurer sets the date and checks who signs.<br>3. OrgFin checks the resolution, the fund shares, the officers and the balance of every fund.<br>4. OrgFin gives the DV its number, keeps it as it was printed, and locks the amount. |
| If a fund is short | OrgFin names the fund and what is missing. Nothing is issued |
| If the project is over its budget | OrgFin warns, and the Treasurer decides |
| After | The DV is ready to print and sign. No money has moved |
| Manual | [Expenses and the DV](/manual/expenses) |
