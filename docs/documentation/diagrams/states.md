---
title: "State and sequence diagrams"
description: "State and sequence diagrams of OrgFin: the stages of an expense and other records, and what happens inside the app at each step."
pageClass: diagrams
aside: false
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# States and sequences

## States

A state diagram shows the stages of one record, and what moves it from one to the next. OrgFin refuses any other step, except those in the notes below a diagram.

### An expense

```mermaid
stateDiagram-v2
    [*] --> Proposed : budget lines typed
    Proposed --> Approved : resolution chosen
    Approved --> DVissued : DV issued
    DVissued --> Signed : signatures recorded
    Signed --> CashReady : withdrawn from the bank
    Signed --> Released : cash was on hand
    CashReady --> Released : payee has the cash
    Released --> ReceiptsIn : receipts complete
    ReceiptsIn --> Liquidated : report issued
    ReceiptsIn --> Released : receipts opened again
    Liquidated --> Released : receipts opened again
    Liquidated --> Closed : report adopted
    Closed --> [*]
    DVissued : DV issued
    CashReady : Cash ready
    ReceiptsIn : Receipts in
```

- An expense can be **cancelled** at any stage up to Released, and stays cancelled. Its DV number is kept as void. A corrected copy starts as a new expense.
- A **reimbursement** has its receipts from the start, so it goes straight from Released to Receipts in. It can be cancelled until its report is issued.
- An **additional payment** follows the expense it belongs to once it is released. One report closes both.

### A semester

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Planned
    Planned --> Open : books start, or the one before it ends
    Open --> Closed : ended
    Closed --> [*]
```

Only one semester is open at a time. **Planned** lasts only for a moment, while OrgFin closes one semester and opens the next.

### An enrollment session

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Running : started
    Running --> Paused : break
    Paused --> Running : resumed
    Running --> Ended : cash counted
    Paused --> Ended : cash counted
    Ended --> [*]
```

### A promissory note

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Unpaid : written or imported
    Unpaid --> Paid : collected in full
    Paid --> Unpaid : payment undone
    Unpaid --> Void : voided, with a reason
    Void --> [*]
```

A note is overdue when its promised date has passed. That is worked out from the date and is not a state.

### A numbered document

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Issued : gets the next number
    Issued --> Void : cancelled or replaced
    Void --> [*]
```

What is printed on a document never changes after it is issued, and a void number is not used again. The one exception is [removing a former member's details](/documentation/data#removing-old-details).

## Sequences

A sequence diagram shows what the parts say to each other, from top to bottom. The parts are the ones on the [structure diagram](/documentation/diagrams/#structure).

### Recording a payment

Every movement of money takes this path. The window sends what happened, and the layers below work out which fund gets how much. Only for [other income](/manual/income) does the Treasurer type the shares.

```mermaid
sequenceDiagram
    actor T as Treasurer
    participant W as Window
    participant S as Services
    participant P as Postings
    participant L as Ledger guard
    participant D as SQLite
    T->>W: Student, amount, receipt number
    W->>S: collect
    S->>S: Is the session running? Are the date and items right?
    S->>P: record the collection
    P->>D: read the fees and what is still owed
    P->>P: split the amount among the funds
    P->>L: post the entry
    L->>L: work out the split again and compare
    alt they agree and nothing goes below zero
        L->>D: write the entry and its lines
        D->>D: triggers check it once more
        S-->>W: saved, and what is still owed
        W-->>T: The payment is on the list
    else anything is wrong
        L-->>S: refused, nothing is written
        S-->>W: the reason
        W-->>T: The message, with the form still filled in
    end
```

### Making and restoring a backup

```mermaid
sequenceDiagram
    actor T as Treasurer
    participant O as OrgFin
    participant C as Credential store
    participant B as The books
    participant F as Backup file
    T->>O: Save a backup
    O->>C: ask for the passphrase
    C-->>O: passphrase
    O->>B: check that the books are whole and balance
    O->>B: copy the database and the attached files
    O->>O: list the checksum of each file, then encrypt
    O->>F: write
    O->>F: read back and compare
    O-->>T: Saved
    T->>O: Restore from a backup, with its passphrase
    O->>F: read and decrypt
    O->>O: compare every checksum, and open the copy in a separate folder
    opt there are books on this computer
        O->>B: back them up first
    end
    O->>B: put the restored books in place
    alt they open
        O-->>T: Restored
    else they don't
        O->>B: put the earlier books back
        O-->>T: The reason
    end
```

### Installing an update

```mermaid
sequenceDiagram
    actor T as Treasurer
    participant O as OrgFin
    participant G as GitHub
    participant B as The books
    T->>O: Sign in, or check for updates
    O->>G: Which versions are published?
    G-->>O: versions and what changed
    O-->>T: The newer version, if there is one
    T->>O: Back up and install
    O->>O: Is an enrollment session open? Is there a passphrase?
    O->>G: download that version
    G-->>O: file and its signature
    O->>O: check the signature with the project's key
    alt signature is right
        O->>B: back up the books
        O->>O: install and open again as the new version
        opt the new version changes the database
            O->>B: back up, then update the books
            Note over O,B: If that fails, the books are put back as they were
        end
        O-->>T: Sign-in page
    else signature is wrong
        O-->>T: Refused, nothing is installed
    end
```
