-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 6: attendance as the fines sheet has it, and
-- waivers with a date.

-- A row is now what is known about one member at one event, misses or not.
-- NULL is a blank cell: nothing recorded, so no fine.
--
-- The table is rebuilt because a CHECK cannot be altered. No screen wrote to
-- it before this migration. If someone filled it by hand and collected on it,
-- the foreign keys refuse the DROP and the books stay as they were.
CREATE TABLE fine_before AS SELECT * FROM fine;
DROP VIEW fine_due;
DROP TABLE fine;

CREATE TABLE fine (
    id               INTEGER PRIMARY KEY,
    fine_event_id    INTEGER NOT NULL REFERENCES fine_event(id),
    member_id        INTEGER NOT NULL REFERENCES member(id),
    missed_sign_in   INTEGER CHECK (missed_sign_in IN (0, 1)),
    missed_sign_out  INTEGER CHECK (missed_sign_out IN (0, 1)),
    waived_reason    TEXT CHECK (waived_reason IS NULL OR length(trim(waived_reason)) > 0),
    waived_on        TEXT CHECK (waived_on IS NULL OR date(waived_on) IS waived_on),
    UNIQUE (fine_event_id, member_id),
    CHECK (missed_sign_in IS NOT NULL OR missed_sign_out IS NOT NULL),
    CHECK (waived_reason IS NULL OR COALESCE(missed_sign_in, 0) + COALESCE(missed_sign_out, 0) > 0),
    CHECK (waived_on IS NULL OR waived_reason IS NOT NULL)
) STRICT;

INSERT INTO fine (id, fine_event_id, member_id, missed_sign_in, missed_sign_out, waived_reason)
SELECT id, fine_event_id, member_id, missed_sign_in, missed_sign_out, waived_reason FROM fine_before;
DROP TABLE fine_before;

CREATE INDEX fine_member ON fine (member_id);
CREATE INDEX payment_fine ON payment (fine_id) WHERE fine_id IS NOT NULL;

-- The amount is derived, never stored.
CREATE VIEW fine_due AS
SELECT f.id AS fine_id, f.member_id, e.semester_id,
       CASE WHEN f.waived_reason IS NOT NULL THEN 0
            ELSE (COALESCE(f.missed_sign_in, 0) + COALESCE(f.missed_sign_out, 0)) * e.rate_per_miss
       END AS amount
FROM fine f JOIN fine_event e ON e.id = f.fine_event_id;

-- Once a fine is paid or promised, what it was for cannot change under it.
CREATE TRIGGER fine_settled_is_fixed
BEFORE UPDATE ON fine
WHEN (SELECT COALESCE(SUM(amount), 0) FROM payment WHERE fine_id = OLD.id) <> 0
  OR EXISTS (SELECT 1 FROM promissory_note_fine pf JOIN promissory_note n ON n.id = pf.promissory_note_id
              WHERE pf.fine_id = OLD.id AND n.status <> 'void')
BEGIN
    SELECT RAISE(ABORT, 'this fine is paid or on a promissory note; undo that first');
END;

INSERT INTO income_category (code, name, kind, sort_order)
VALUES ('FINES', 'Fines Collection', 'fines', 0);
