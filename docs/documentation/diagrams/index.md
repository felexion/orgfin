---
title: "System architecture and deployment diagrams"
description: "Diagrams of the OrgFin system: what the app is made of, where it runs, and links to its use case, data flow, activity and entity diagrams."
pageClass: diagrams
aside: false
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# System diagrams

These pages describe OrgFin in pictures: who uses it, what goes in and out, what happens in each task, and how the records are connected. They are for students, reviewers and developers. To learn the screens, read the [user manual](/manual/).

| Page | Diagrams | Question it answers |
| --- | --- | --- |
| This page | Structure, deployment | What is OrgFin made of, and where does it run? |
| [Use cases](/documentation/diagrams/use-cases) | Use case diagrams | Who does what with it? |
| [Data flow](/documentation/diagrams/data-flow) | Context diagram, level 0 and level 1 | What goes in, where is it kept, and what comes out? |
| [Activities](/documentation/diagrams/activities) | Activity diagrams | What are the steps of each task, and who does them? |
| [States and sequences](/documentation/diagrams/states) | State and sequence diagrams | What stages does a record go through? What do the parts say to each other? |
| [Entity relationships](/documentation/diagrams/entities) | Entity relationship diagrams | What tables are there, and how are they connected? |

Click **Enlarge** under a diagram to see it at full size.

## Structure

OrgFin is one program with four layers. Each layer talks only to the one below it, so no screen can write to the database directly.

```mermaid
flowchart TB
    subgraph window["Window (React and TypeScript)"]
        pages["Pages<br/>enrollment, expenses, statements and the others"]
        manual["The manual and the legal pages, built in"]
    end
    subgraph shell["Desktop shell (Tauri, Rust)"]
        commands["Commands<br/>one for each action, only after sign-in"]
        updates["Updater"]
        vault["Passphrase keeper"]
    end
    subgraph services["Services (orgfin-app, Rust)"]
        work["Bookkeeping services<br/>rules of each task"]
        print["Printing<br/>Typst for PDF, Excel sheets"]
        backup["Backup and restore"]
    end
    subgraph database["Database layer (orgfin-db, Rust)"]
        postings["Postings<br/>works out the journal lines"]
        ledger["Ledger guard<br/>works them out again and compares"]
        sqlite["SQLite<br/>tables, views and triggers"]
    end
    pages -->|"asks for an action"| commands
    commands --> work
    commands --> print
    commands --> backup
    commands --> updates
    commands --> vault
    work -->|"moves money"| postings
    work -->|"keeps other records"| sqlite
    print -->|"reads"| sqlite
    backup -->|"copies"| sqlite
    postings --> ledger
    ledger -->|"writes the entry"| sqlite
```

| Layer | Source code | What it must never do |
| --- | --- | --- |
| Window | `app/src` | Work out where money goes |
| Desktop shell | `app/src-tauri` | Hold a bookkeeping rule |
| Services | `crates/orgfin-app` | Write journal lines itself |
| Database layer | `crates/orgfin-db` | Accept an entry that does not balance |

## Deployment

Everything runs on one computer. There is no server. The internet is used only to look for an update and to download it, and only when someone asks.

```mermaid
flowchart LR
    subgraph computer["The Treasurer's computer"]
        app["OrgFin"]
        subgraph folder["OrgFin folder"]
            db[("orgfin.sqlite<br/>the books")]
            files[("attachments<br/>PDFs and scans")]
            auto[("backups<br/>automatic, encrypted")]
            login[("login.json<br/>username and password hash")]
        end
        store[("Credential store<br/>backup passphrase")]
        viewer["PDF viewer and printer"]
    end
    usb[("USB drive<br/>saved backup")]
    github["GitHub<br/>published versions"]
    app <--> db
    app <--> files
    app --> auto
    app <--> login
    app <--> store
    app -->|"opens papers"| viewer
    app <-->|"saves, restores"| usb
    app -->|"asks for the newest version"| github
    github -->|"signed update"| app
```

What each file holds is under [Data, privacy and backups](/documentation/data).

## About these diagrams

- They describe the version on [What is built, what is next](/documentation/status). The entity diagrams are made from the database's own scripts. The others are drawn by hand from the code and the manual.
- They are written in [Mermaid](https://mermaid.js.org), as text inside the page. GitHub shows them too, and anyone can suggest a change.
- Names of officers are roles. Your organization may call them something else.
