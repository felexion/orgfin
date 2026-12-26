-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 9: closing a semester. What was counted when it
-- closed, and the locks on everything that belongs to a closed semester.

-- Who closed a semester, and the entry that moved its leftovers on. There is
-- no entry when every fund was empty.
CREATE TABLE semester_closing (
    semester_id  INTEGER PRIMARY KEY REFERENCES semester(id),
    closed_on    TEXT    NOT NULL CHECK (date(closed_on) IS closed_on),
    closed_by    TEXT    NOT NULL CHECK (length(trim(closed_by)) > 0),
    carried      INTEGER NOT NULL CHECK (carried >= 0),
    entry_id     INTEGER UNIQUE REFERENCES journal_entry(id)
) STRICT;

-- The last cash count of a semester. A difference needs an explanation.
CREATE TABLE semester_cash_count (
    semester_id  INTEGER NOT NULL REFERENCES semester(id),
    location_id  INTEGER NOT NULL REFERENCES location(id),
    expected     INTEGER NOT NULL,
    counted      INTEGER NOT NULL CHECK (counted >= 0),
    note         TEXT,
    PRIMARY KEY (semester_id, location_id),
    CHECK (counted = expected OR length(trim(COALESCE(note, ''))) > 0)
) STRICT, WITHOUT ROWID;

CREATE TRIGGER semester_closing_final_update BEFORE UPDATE ON semester_closing
BEGIN SELECT RAISE(ABORT, 'the record of a closed semester cannot change'); END;
CREATE TRIGGER semester_closing_final_delete BEFORE DELETE ON semester_closing
BEGIN SELECT RAISE(ABORT, 'the record of a closed semester cannot change'); END;
CREATE TRIGGER semester_cash_count_final_update BEFORE UPDATE ON semester_cash_count
BEGIN SELECT RAISE(ABORT, 'the record of a closed semester cannot change'); END;
CREATE TRIGGER semester_cash_count_final_delete BEFORE DELETE ON semester_cash_count
BEGIN SELECT RAISE(ABORT, 'the record of a closed semester cannot change'); END;

-- ---------------------------------------------------------------------------
-- A closed semester stays as it was. The journal already refuses entries in
-- it. Unpaid notes and fines stay with the member, so those can still be paid,
-- waived or voided.
-- ---------------------------------------------------------------------------

CREATE TRIGGER fund_closed_insert BEFORE INSERT ON fund
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER fund_closed_update BEFORE UPDATE ON fund
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

CREATE TRIGGER fee_item_closed_insert BEFORE INSERT ON fee_item
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER fee_item_closed_update BEFORE UPDATE ON fee_item
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER fee_item_closed_delete BEFORE DELETE ON fee_item
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

CREATE TRIGGER enrollment_closed_insert BEFORE INSERT ON enrollment
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER enrollment_closed_delete BEFORE DELETE ON enrollment
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER enrollment_session_closed_insert BEFORE INSERT ON enrollment_session
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

CREATE TRIGGER fine_event_closed_insert BEFORE INSERT ON fine_event
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER fine_event_closed_update BEFORE UPDATE ON fine_event
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER fine_event_closed_delete BEFORE DELETE ON fine_event
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

CREATE TRIGGER fine_closed_insert BEFORE INSERT ON fine
WHEN (SELECT s.status FROM fine_event e JOIN semester s ON s.id = e.semester_id
       WHERE e.id = NEW.fine_event_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER fine_closed_update
BEFORE UPDATE OF fine_event_id, member_id, missed_sign_in, missed_sign_out ON fine
WHEN (SELECT s.status FROM fine_event e JOIN semester s ON s.id = e.semester_id
       WHERE e.id = OLD.fine_event_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER fine_closed_delete BEFORE DELETE ON fine
WHEN (SELECT s.status FROM fine_event e JOIN semester s ON s.id = e.semester_id
       WHERE e.id = OLD.fine_event_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

CREATE TRIGGER project_closed_insert BEFORE INSERT ON project
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER project_closed_update BEFORE UPDATE ON project
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER allocation_entry_closed_insert BEFORE INSERT ON allocation_entry
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER expense_closed_insert BEFORE INSERT ON expense
WHEN (SELECT s.status FROM project p JOIN semester s ON s.id = p.semester_id
       WHERE p.id = NEW.project_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

-- Money carried from an earlier semester is not an opening balance.
CREATE TRIGGER journal_entry_opening_once BEFORE INSERT ON journal_entry
WHEN NEW.kind = 'opening_balance' AND EXISTS (SELECT 1 FROM semester WHERE status = 'closed')
BEGIN SELECT RAISE(ABORT, 'Opening balances are only for the first semester in OrgFin.'); END;
