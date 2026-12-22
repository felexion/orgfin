-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 3: enrollment sessions that start, pause, resume
-- and end; files attached to resolutions and expenses; the look of the app.

-- ---------------------------------------------------------------------------
-- Enrollment sessions
-- ---------------------------------------------------------------------------

-- Which enrollment day the session serves: 1 to 4 for that year level, 5 for
-- late and irregular students. The same day can have several sessions.
ALTER TABLE enrollment_session ADD COLUMN day INTEGER
    CHECK (day IS NULL OR day BETWEEN 1 AND 5);
-- The treasurer's local date; opened_at is UTC.
ALTER TABLE enrollment_session ADD COLUMN held_on TEXT
    CHECK (held_on IS NULL OR date(held_on) IS held_on);
ALTER TABLE enrollment_session ADD COLUMN paused_at TEXT;
-- Snapshot at the end: starting cash plus what the session had collected by
-- then. A correction made later does not change what was counted against.
ALTER TABLE enrollment_session ADD COLUMN expected_cash INTEGER;

CREATE TRIGGER enrollment_session_end
BEFORE UPDATE OF closed_at ON enrollment_session
WHEN OLD.closed_at IS NULL AND NEW.closed_at IS NOT NULL
 AND (NEW.paused_at IS NOT NULL OR (NEW.day IS NOT NULL AND NEW.expected_cash IS NULL))
BEGIN
    SELECT RAISE(ABORT, 'an ended session needs its expected cash and cannot stay paused');
END;

-- An ended session is final; only its Summary of Collection can be attached.
CREATE TRIGGER enrollment_session_ended_is_final
BEFORE UPDATE ON enrollment_session
WHEN OLD.closed_at IS NOT NULL
 AND (NEW.closed_at IS NOT OLD.closed_at OR NEW.opened_at IS NOT OLD.opened_at
   OR NEW.semester_id IS NOT OLD.semester_id OR NEW.day IS NOT OLD.day
   OR NEW.held_on IS NOT OLD.held_on OR NEW.paused_at IS NOT OLD.paused_at
   OR NEW.first_receipt_no IS NOT OLD.first_receipt_no
   OR NEW.opening_cash IS NOT OLD.opening_cash OR NEW.counted_cash IS NOT OLD.counted_cash
   OR NEW.expected_cash IS NOT OLD.expected_cash)
BEGIN
    SELECT RAISE(ABORT, 'an ended session cannot be changed or reopened; start a new one');
END;

-- Nothing new is recorded in a paused or ended session. A corrected
-- collection keeps its original's session, so it is let through.
CREATE TRIGGER collection_receipt_session_running
BEFORE INSERT ON collection_receipt
WHEN NEW.session_id IS NOT NULL AND NEW.replaces_receipt_id IS NULL
 AND EXISTS (SELECT 1 FROM enrollment_session
              WHERE id = NEW.session_id AND (closed_at IS NOT NULL OR paused_at IS NOT NULL))
BEGIN
    SELECT RAISE(ABORT, 'the enrollment session is not running');
END;

CREATE TRIGGER enrollment_session_running
BEFORE INSERT ON enrollment
WHEN EXISTS (SELECT 1 FROM enrollment_session
              WHERE id = NEW.session_id AND (closed_at IS NOT NULL OR paused_at IS NOT NULL))
BEGIN
    SELECT RAISE(ABORT, 'the enrollment session is not running');
END;

-- An enrollment whose payments were all undone can be taken up again in a
-- later session. Anything else about it stays fixed.
DROP TRIGGER enrollment_keys_fixed;
CREATE TRIGGER enrollment_keys_fixed
BEFORE UPDATE OF semester_id, member_id ON enrollment
BEGIN
    SELECT RAISE(ABORT, 'an enrollment cannot move to another semester or member');
END;

CREATE TRIGGER enrollment_session_moves_unpaid
BEFORE UPDATE OF session_id ON enrollment
WHEN NEW.session_id IS NOT OLD.session_id
 AND ((SELECT paid FROM enrollment_balance WHERE enrollment_id = OLD.id) <> 0
      OR NOT EXISTS (SELECT 1 FROM enrollment_session
                      WHERE id = NEW.session_id AND semester_id = OLD.semester_id
                        AND closed_at IS NULL AND paused_at IS NULL))
BEGIN
    SELECT RAISE(ABORT, 'only an unpaid enrollment can move, and only to a running session');
END;

-- A charge can be dropped again once every payment on it has been reversed,
-- so an optional item taken by mistake can be fixed.
DROP TRIGGER enrollment_charge_no_delete_after_payment;
CREATE TRIGGER enrollment_charge_no_delete_after_payment
BEFORE DELETE ON enrollment_charge
WHEN (SELECT paid FROM enrollment_balance WHERE enrollment_id = OLD.enrollment_id) <> 0
BEGIN
    SELECT RAISE(ABORT, 'an enrollment charge cannot be removed once payments exist');
END;

INSERT INTO income_category (code, name, kind, sort_order)
VALUES ('ENROLLMENT', 'Enrollment Collection', 'enrollment', 0);

-- ---------------------------------------------------------------------------
-- Files attached to records
-- ---------------------------------------------------------------------------

-- A scan of the signed resolution, or the receipts of an expense. Allowed at
-- any stage, since the signed paper usually comes after the record is locked.
-- Removing one only hides it: the row and the file stay.
CREATE TABLE record_file (
    id             INTEGER PRIMARY KEY,
    attachment_id  INTEGER NOT NULL REFERENCES attachment(id),
    resolution_id  INTEGER REFERENCES resolution(id),
    expense_id     INTEGER REFERENCES expense(id),
    file_name      TEXT    NOT NULL CHECK (length(trim(file_name)) > 0),
    added_at       TEXT    NOT NULL,
    removed_at     TEXT,
    CHECK ((resolution_id IS NULL) <> (expense_id IS NULL))
) STRICT;

CREATE UNIQUE INDEX record_file_resolution ON record_file (resolution_id, attachment_id)
    WHERE resolution_id IS NOT NULL AND removed_at IS NULL;
CREATE UNIQUE INDEX record_file_expense ON record_file (expense_id, attachment_id)
    WHERE expense_id IS NOT NULL AND removed_at IS NULL;

CREATE TRIGGER record_file_only_removed
BEFORE UPDATE ON record_file
WHEN OLD.removed_at IS NOT NULL OR NEW.removed_at IS NULL
  OR NEW.attachment_id IS NOT OLD.attachment_id OR NEW.resolution_id IS NOT OLD.resolution_id
  OR NEW.expense_id IS NOT OLD.expense_id OR NEW.file_name IS NOT OLD.file_name
  OR NEW.added_at IS NOT OLD.added_at
BEGIN
    SELECT RAISE(ABORT, 'an attached file can only be removed');
END;
CREATE TRIGGER record_file_no_delete
BEFORE DELETE ON record_file
BEGIN
    SELECT RAISE(ABORT, 'an attached file can only be removed');
END;

-- ---------------------------------------------------------------------------
-- The look of the app
-- ---------------------------------------------------------------------------

ALTER TABLE org ADD COLUMN accent TEXT NOT NULL DEFAULT '#1f8a5b'
    CHECK (length(accent) = 7 AND accent GLOB '#[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]');
ALTER TABLE org ADD COLUMN theme TEXT NOT NULL DEFAULT 'system'
    CHECK (theme IN ('light', 'dark', 'system'));
