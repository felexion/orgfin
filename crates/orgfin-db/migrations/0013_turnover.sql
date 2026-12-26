-- SPDX-License-Identifier: GPL-3.0-or-later
-- Turning over to the next officers, and the meetings on the calendar. Other
-- deadlines are computed from the records they belong to.

-- ---------------------------------------------------------------------------
-- Turnover
-- ---------------------------------------------------------------------------

INSERT INTO doc_type (code, name, pattern, reset_period)
SELECT 'TR', 'Turnover Report', pattern, reset_period FROM doc_type WHERE code = 'DV';

-- A semester that closed with a turnover. Everything it held is in the next
-- semester's Funds from the Previous Administration (journal kind `turnover`).
CREATE TABLE turnover (
    semester_id  INTEGER PRIMARY KEY REFERENCES semester(id),
    document_id  INTEGER NOT NULL UNIQUE REFERENCES document(id),
    -- When the treasurer said that the books are handed over.
    finished_on  TEXT    CHECK (finished_on IS NULL OR date(finished_on) IS finished_on)
) STRICT;
CREATE TRIGGER turnover_locked BEFORE UPDATE ON turnover
WHEN NEW.semester_id IS NOT OLD.semester_id OR NEW.document_id IS NOT OLD.document_id
  OR OLD.finished_on IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'A turnover can''t be changed.'); END;
CREATE TRIGGER turnover_no_delete BEFORE DELETE ON turnover
BEGIN SELECT RAISE(ABORT, 'A turnover can''t be changed.'); END;

-- ---------------------------------------------------------------------------
-- Calendar
-- ---------------------------------------------------------------------------

-- Meetings where the treasurer reports. They hold no money, so they can be
-- changed and deleted.
CREATE TABLE meeting (
    id       INTEGER PRIMARY KEY,
    name     TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    held_on  TEXT    NOT NULL CHECK (date(held_on) IS held_on),
    note     TEXT
) STRICT;
