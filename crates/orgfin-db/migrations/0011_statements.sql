-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 11: checking cash and passbooks against the books,
-- bank interest and charges, receipt booklets, the statements for a period, and
-- semesters with no planned end.

-- The last day of a semester or school year is often not known when it starts.
-- When it closes, semester_closing.closed_on says when it ended.
ALTER TABLE academic_year ALTER COLUMN ends_on DROP NOT NULL;
ALTER TABLE semester ALTER COLUMN ends_on DROP NOT NULL;

-- What a bank adjustment is. The journal says only that it touched a bank.
CREATE TABLE bank_adjustment (
    entry_id  INTEGER PRIMARY KEY REFERENCES journal_entry(id),
    type      TEXT    NOT NULL CHECK (type IN ('interest', 'tax', 'charge'))
) STRICT;
CREATE TRIGGER bank_adjustment_matches BEFORE INSERT ON bank_adjustment
WHEN NOT EXISTS (SELECT 1 FROM journal_entry e JOIN journal_line l ON l.entry_id = e.id
                  WHERE e.id = NEW.entry_id AND e.kind = 'bank_adjustment'
                    AND (l.amount > 0) = (NEW.type = 'interest'))
BEGIN SELECT RAISE(ABORT, 'interest adds to a bank account; tax and charges take from it'); END;
CREATE TRIGGER bank_adjustment_no_update BEFORE UPDATE ON bank_adjustment
BEGIN SELECT RAISE(ABORT, 'the journal is append-only; undo the entry instead'); END;
CREATE TRIGGER bank_adjustment_no_delete BEFORE DELETE ON bank_adjustment
BEGIN SELECT RAISE(ABORT, 'the journal is append-only; undo the entry instead'); END;

-- ---------------------------------------------------------------------------
-- Cash counts and passbook checks
-- ---------------------------------------------------------------------------

-- What was really in a place, beside what the books said that day. `expected`
-- is a snapshot: a later entry must not change what was checked against.
-- `last_entry_id` tells whether anything was recorded since.
CREATE TABLE cash_check (
    id             INTEGER PRIMARY KEY,
    semester_id    INTEGER NOT NULL REFERENCES semester(id),
    location_id    INTEGER NOT NULL REFERENCES location(id),
    checked_on     TEXT    NOT NULL CHECK (date(checked_on) IS checked_on),
    checked_by     TEXT    NOT NULL CHECK (length(trim(checked_by)) > 0),
    expected       INTEGER NOT NULL,
    found          INTEGER NOT NULL CHECK (found >= 0),
    last_entry_id  INTEGER NOT NULL,
    note           TEXT,
    created_at     TEXT    NOT NULL,
    removed_at     TEXT
) STRICT;
CREATE INDEX cash_check_place ON cash_check (location_id, checked_on);

-- The pieces of each bill and coin of a count.
CREATE TABLE cash_check_piece (
    check_id      INTEGER NOT NULL REFERENCES cash_check(id),
    denomination  INTEGER NOT NULL CHECK (denomination > 0),
    pieces        INTEGER NOT NULL CHECK (pieces > 0),
    PRIMARY KEY (check_id, denomination)
) STRICT, WITHOUT ROWID;

-- Entries in the books that the passbook did not show yet.
CREATE TABLE cash_check_pending (
    check_id  INTEGER NOT NULL REFERENCES cash_check(id),
    entry_id  INTEGER NOT NULL REFERENCES journal_entry(id),
    PRIMARY KEY (check_id, entry_id)
) STRICT, WITHOUT ROWID;

CREATE TRIGGER cash_check_closed_insert BEFORE INSERT ON cash_check
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER cash_check_only_removed BEFORE UPDATE ON cash_check
WHEN OLD.removed_at IS NOT NULL OR NEW.removed_at IS NULL
  OR (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
  OR NEW.semester_id IS NOT OLD.semester_id OR NEW.location_id IS NOT OLD.location_id
  OR NEW.checked_on IS NOT OLD.checked_on OR NEW.checked_by IS NOT OLD.checked_by
  OR NEW.expected IS NOT OLD.expected OR NEW.found IS NOT OLD.found
  OR NEW.last_entry_id IS NOT OLD.last_entry_id OR NEW.note IS NOT OLD.note
  OR NEW.created_at IS NOT OLD.created_at
BEGIN SELECT RAISE(ABORT, 'A cash count or passbook check can''t change. Remove it and check again.'); END;
CREATE TRIGGER cash_check_no_delete BEFORE DELETE ON cash_check
BEGIN SELECT RAISE(ABORT, 'A cash count or passbook check can''t change. Remove it and check again.'); END;

-- ---------------------------------------------------------------------------
-- Receipt booklets
-- ---------------------------------------------------------------------------

-- A booklet covers the receipts with a number in its range, dated while it was
-- in use. Another booklet may repeat the numbers later, as printers do.
CREATE TABLE receipt_booklet (
    id            INTEGER PRIMARY KEY,
    first_no      TEXT    NOT NULL CHECK (first_no <> '' AND first_no NOT GLOB '*[^0-9]*'),
    last_no       TEXT    NOT NULL CHECK (last_no <> '' AND last_no NOT GLOB '*[^0-9]*'),
    started_on    TEXT    NOT NULL CHECK (date(started_on) IS started_on),
    finished_on   TEXT    CHECK (finished_on IS NULL OR date(finished_on) IS finished_on),
    created_at    TEXT    NOT NULL,
    first_serial  INTEGER GENERATED ALWAYS AS (CAST(first_no AS INTEGER)) VIRTUAL,
    last_serial   INTEGER GENERATED ALWAYS AS (CAST(last_no AS INTEGER)) VIRTUAL,
    CHECK (CAST(first_no AS INTEGER) <= CAST(last_no AS INTEGER)),
    CHECK (finished_on IS NULL OR finished_on >= started_on)
) STRICT;

-- ---------------------------------------------------------------------------
-- Statements for a period
-- ---------------------------------------------------------------------------

INSERT INTO doc_type (code, name, pattern, reset_period)
SELECT 'FM', 'Fund Movement Report', pattern, reset_period FROM doc_type WHERE code = 'DV';

-- The days an issued statement covers.
CREATE TABLE period_statement (
    document_id  INTEGER PRIMARY KEY REFERENCES document(id),
    semester_id  INTEGER NOT NULL REFERENCES semester(id),
    from_on      TEXT    NOT NULL CHECK (date(from_on) IS from_on),
    to_on        TEXT    NOT NULL CHECK (date(to_on) IS to_on),
    CHECK (from_on <= to_on)
) STRICT;
CREATE INDEX period_statement_semester ON period_statement (semester_id);
