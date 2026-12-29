// SPDX-License-Identifier: GPL-3.0-or-later
//! Books made with each published version of OrgFin still open, with every
//! amount as it was. They are in `tests/books`, one backup or more for each
//! version, with the passphrase `common::PASS`. The organization and people in
//! them are invented. Files are added when a version is published, and never
//! replaced: a book made by a newer OrgFin would prove nothing.

#![allow(clippy::inconsistent_digit_grouping)]

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::PASS;
use orgfin_app::store::check_health;
use orgfin_app::{backup, documents, overview, settings, Store};

struct Book {
    file: &'static str,
    /// Funds that hold something, by code.
    funds: &'static [(&'static str, i64)],
    entries: i64,
    documents: i64,
}

const BOOKS: [Book; 2] = [
    Book {
        file: "0.2.0-alpha.1-members.orgfin",
        funds: &[("FINES", 100_00), ("PP", 445_00), ("SA", 205_00)],
        entries: 3,
        documents: 3,
    },
    Book {
        file: "0.2.0-alpha.1-spending.orgfin",
        funds: &[("MF", 4_400_00), ("SA", 4_600_00)],
        entries: 7,
        documents: 5,
    },
];

#[test]
fn books_of_every_published_version_open() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/books");
    let mut files: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, BOOKS.map(|b| b.file), "every file is listed here");

    for book in BOOKS {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let mut conn = Some(store.open().unwrap());
        backup::restore(&mut conn, &store, &folder.join(book.file), PASS, None)
            .unwrap_or_else(|e| panic!("{}: {e}", book.file));
        let conn = conn.unwrap();
        check_health(&conn).unwrap();

        let codes: BTreeMap<i64, String> = settings::settings(&conn)
            .unwrap()
            .funds
            .into_iter()
            .map(|f| (f.id, f.code))
            .collect();
        let shown = overview::overview(&conn, "2026-12-01").unwrap();
        let mut funds: Vec<(&str, i64)> = shown
            .funds
            .iter()
            .filter(|f| f.cash != 0)
            .map(|f| (codes[&f.id].as_str(), f.cash))
            .collect();
        funds.sort_unstable();
        assert_eq!(funds, book.funds, "{}", book.file);
        assert_eq!(shown.total, funds.iter().map(|f| f.1).sum::<i64>());
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(
            (count("journal_entry"), count("document")),
            (book.entries, book.documents),
            "{}",
            book.file
        );
        // The papers issued then are the same files now.
        let papers: Vec<i64> = conn
            .prepare("SELECT id FROM document")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for id in papers {
            let (_, _, pdf) = documents::document_pdf(&conn, &store, id).unwrap();
            assert!(pdf.starts_with(b"%PDF"));
        }
    }
}
