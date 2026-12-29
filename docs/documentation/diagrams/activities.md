---
title: "Activity diagrams"
description: "Activity diagrams of OrgFin: a semester from start to end, an expense, an enrollment day, fines, petty cash and closing."
pageClass: diagrams
aside: false
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Activity diagrams

These show the steps of the main tasks in order, with the decisions between them. The groups name who does each step. A small circle is the start, a double circle is the end, and a diamond is a question.

## A semester from start to end

```mermaid
flowchart TB
    start((" ")) --> setup["Set up the books and the backup passphrase"]
    setup --> enroll["Take enrollment payments"]
    enroll --> plan["Adopt the plan and record resolutions"]
    plan --> work["Collect, spend and liquidate"]
    work --> check["Count the cash and check the passbook"]
    check --> report["Report at a meeting"]
    report --> over{"Is the semester over?"}
    over -->|"No"| work
    over -->|"Yes"| finish["Finish the open expenses"]
    finish --> officers{"Do new officers take over?"}
    officers -->|"No"| close["End the semester"]
    officers -->|"Yes"| turnover["End the school year and turn over the books"]
    close --> next["The next semester is open"]
    turnover --> next
    next --> stop((("&nbsp;")))
```

The plan can also come before enrollment. OrgFin does not ask for an order between the two.

## An expense, from resolution to liquidation

```mermaid
flowchart TB
    subgraph body["Student body"]
        start((" ")) --> adopt["Adopt the resolution"]
        adoptlr["Adopt the liquidation report"]
    end
    subgraph treasurer["Treasurer, in OrgFin"]
        prepare["Prepare the expense: lines and fund shares"]
        enough{"Is every fund enough?"}
        fix["Change the shares, or wait for income"]
        issue["Issue the DV"]
        where{"Is the cash in the bank?"}
        withdraw["Record the withdrawal"]
        release["Record the release"]
        enter["Enter the receipts"]
        compare{"Receipts against the release?"}
        crr["Receive the unspent cash and issue the CRR"]
        extra["Additional payment, with a new resolution and DV"]
        report["Issue the liquidation report"]
        close["Record the adoption. The leftover budget goes back to its fund"]
        stop((("&nbsp;")))
    end
    subgraph officers["President and Adviser"]
        sign["Sign the DV, with the Treasurer"]
    end
    subgraph payee["Payee"]
        receive["Receive the cash"]
        spend["Spend it and keep the receipts"]
    end
    subgraph auditor["Auditor"]
        audit["Check the original receipts"]
    end
    adopt --> prepare --> enough
    enough -->|"No"| fix --> enough
    enough -->|"Yes"| issue --> sign --> where
    where -->|"Yes"| withdraw --> release
    where -->|"No, on hand"| release
    release --> receive --> spend --> enter --> compare
    compare -->|"Less"| crr --> audit
    compare -->|"Equal"| audit
    compare -->|"More"| extra --> audit
    audit --> report --> adoptlr --> close --> stop
```

If the organization does not pay for the excess, the extra receipts are left out and nothing is added. See [Liquidation](/manual/liquidation).

## An enrollment day

```mermaid
flowchart TB
    start((" ")) --> open["Start the session: day, first receipt number, starting cash"]
    open --> find["Find the student by name or ID"]
    find --> known{"On the list?"}
    known -->|"No"| add["Add the student"] --> items
    known -->|"Yes"| items["Choose optional items. OrgFin shows the bill"]
    items --> pays["Receive the payment and write the booklet receipt"]
    pays --> least{"At least 40% on the first payment?"}
    least -->|"No"| pays
    least -->|"Yes"| save["Save. OrgFin splits it among the funds"]
    save --> full{"Paid in full?"}
    full -->|"No, will sign a note"| note["Write a promissory note"] --> more
    full -->|"No, will pay later"| more
    full -->|"Yes"| more{"Another student?"}
    more -->|"Yes"| find
    more -->|"No"| numbers["Look for skipped and repeated receipt numbers"]
    numbers --> count["Count the bills and coins"]
    count --> same{"Same as the books?"}
    same -->|"No"| look["Look for the cause. What remains is recorded as a difference"] --> done
    same -->|"Yes"| done["End the session. OrgFin backs up the books"]
    done --> deposit["Deposit the cash"]
    deposit --> stop((("&nbsp;")))
```

## From a missed event to a clearance

```mermaid
flowchart TB
    start((" ")) --> event["Add the event and its fine"]
    event --> mark["Mark who missed the sign-in or the sign-out"]
    mark --> owes{"Did the member miss any?"}
    owes -->|"No"| other
    owes -->|"Yes"| how{"How is it settled?"}
    how -->|"Pays now"| collect["Collect. It goes to the Fines Fund"] --> other
    how -->|"Has a reason"| waive["Waive it and write the reason"] --> other
    how -->|"Can't pay yet"| note["Write a note for fines"]
    note --> late{"Paid on or before the promised date?"}
    late -->|"Yes"| ontime["It goes to the Fines Fund"] --> other
    late -->|"No, later"| overdue["It goes to the Overdue Promissory Payment Fund"] --> other
    other{"Owes anything else?"}
    other -->|"Yes"| statement["Give a Statement of Account"] --> settle["Settle the rest"] --> other
    other -->|"No"| clear["Issue the clearance"]
    clear --> stop((("&nbsp;")))
```

## Petty cash

```mermaid
flowchart TB
    start((" ")) --> resolution["Record the resolution that allows it"]
    resolution --> fund["Set it up: amount, funds, where the cash comes from"]
    fund --> need["Someone needs a small purchase"]
    need --> left{"Is enough left of that fund's petty cash?"}
    left -->|"No"| refill{"Refill it?"}
    refill -->|"Yes"| resolution
    refill -->|"No"| back
    left -->|"Yes"| voucher["Issue the voucher and have it signed"]
    voucher --> receipt["Attach the receipt, or make an AR"]
    receipt --> more{"Is the semester ending?"}
    more -->|"No"| need
    more -->|"Yes"| back["Give back the cash that was not spent"]
    back --> stop((("&nbsp;")))
```

## Ending a semester or school year

```mermaid
flowchart TB
    start((" ")) --> check["OrgFin lists what is not finished"]
    check --> open{"Anything marked To do?"}
    open -->|"Yes"| finish["Liquidate, cancel or end it"] --> check
    open -->|"No"| count["Count Cash on Hand and Petty Cash"]
    count --> same{"Same as the books?"}
    same -->|"No"| why["Write why they differ"] --> officers
    same -->|"Yes"| officers{"Do new officers take over?"}
    officers -->|"No"| next["Enter the next semester and its fees"]
    officers -->|"Yes"| names["Enter the new officers, the next semester and its fees"]
    next --> trial["OrgFin tries the closing and undoes it"]
    names --> trial
    trial --> backup["OrgFin makes a backup"]
    backup --> close["OrgFin closes the semester and opens the next"]
    close --> which{"Was it a turnover?"}
    which -->|"No"| previous["The money is in Funds from the Previous Semester"] --> stop
    which -->|"Yes"| administration["The money is in Funds from the Previous Administration, restricted"]
    administration --> paper["Print and sign the Turnover Report"]
    paper --> secrets["The new Treasurer sets the passphrase and the sign-in"]
    secrets --> copy["Save a backup for the new Treasurer"]
    copy --> stop((("&nbsp;")))
```
