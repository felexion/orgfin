-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 7: promissory notes on screen, the clearance
-- check, and what the Summary of Collection prints.

INSERT INTO income_category (code, name, kind, sort_order)
VALUES ('PROMISSORY', 'Promissory Note Collection', 'promissory', 0);

-- Numbered like every other document.
INSERT INTO doc_type (code, name, pattern, reset_period)
SELECT n.code, n.name, d.pattern, d.reset_period
  FROM (SELECT 'SA' AS code, 'Statement of Account' AS name
        UNION ALL SELECT 'OB', 'Outstanding Balances') n
  JOIN doc_type d ON d.code = 'DV';

ALTER TABLE promissory_note ADD COLUMN voided_on TEXT
    CHECK (voided_on IS NULL OR date(voided_on) IS voided_on);
ALTER TABLE promissory_note ADD COLUMN void_reason TEXT;

-- Old notes come in as the paper has them, even two for one student. A new
-- note still waits until every one of its kind is settled.
DROP INDEX promissory_one_open;
CREATE UNIQUE INDEX promissory_one_open ON promissory_note (member_id, kind)
    WHERE status = 'open' AND imported = 0;

CREATE TRIGGER promissory_settle_first
BEFORE INSERT ON promissory_note
WHEN NEW.imported = 0
 AND EXISTS (SELECT 1 FROM promissory_note
              WHERE member_id = NEW.member_id AND kind = NEW.kind AND status = 'open')
BEGIN
    SELECT RAISE(ABORT, 'the member has a promissory note that is not paid yet; settle that first');
END;

-- A fine from a voided note can go on a new one, so what is unique is the
-- note in force. No screen wrote to this table before this migration.
CREATE TABLE note_fine_before AS SELECT * FROM promissory_note_fine;
DROP TABLE promissory_note_fine;
CREATE TABLE promissory_note_fine (
    promissory_note_id  INTEGER NOT NULL REFERENCES promissory_note(id),
    fine_id             INTEGER NOT NULL REFERENCES fine(id),
    PRIMARY KEY (promissory_note_id, fine_id)
) STRICT, WITHOUT ROWID;
INSERT INTO promissory_note_fine SELECT promissory_note_id, fine_id FROM note_fine_before;
DROP TABLE note_fine_before;
CREATE INDEX promissory_note_fine_fine ON promissory_note_fine (fine_id);

CREATE TRIGGER promissory_note_fine_once
BEFORE INSERT ON promissory_note_fine
WHEN EXISTS (SELECT 1 FROM promissory_note_fine pf JOIN promissory_note n ON n.id = pf.promissory_note_id
              WHERE pf.fine_id = NEW.fine_id AND n.status <> 'void')
BEGIN
    SELECT RAISE(ABORT, 'this fine is already on a promissory note');
END;

-- The pieces of each bill and coin in the box when a session ended.
CREATE TABLE session_cash_count (
    session_id    INTEGER NOT NULL REFERENCES enrollment_session(id),
    denomination  INTEGER NOT NULL CHECK (denomination > 0),
    pieces        INTEGER NOT NULL CHECK (pieces > 0),
    PRIMARY KEY (session_id, denomination)
) STRICT, WITHOUT ROWID;
