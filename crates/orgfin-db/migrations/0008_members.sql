-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 8: budget returned when an expense closes, courses
-- and their tracks, and what the organization promises about members' data.

-- ---------------------------------------------------------------------------
-- Budget returned on closing
-- ---------------------------------------------------------------------------

-- Which expense a closeout belongs to. An expense closes once. Expenses that
-- closed before this migration get theirs right after this script runs.
ALTER TABLE allocation_entry ADD COLUMN expense_id INTEGER REFERENCES expense(id);
CREATE UNIQUE INDEX allocation_entry_closeout ON allocation_entry (expense_id)
    WHERE expense_id IS NOT NULL;
CREATE TRIGGER allocation_entry_closeout_expense
BEFORE INSERT ON allocation_entry
WHEN (NEW.expense_id IS NOT NULL) <> (NEW.kind = 'closeout')
BEGIN
    SELECT RAISE(ABORT, 'a closeout, and nothing else, names the expense that closed');
END;

-- ---------------------------------------------------------------------------
-- Courses and tracks
-- ---------------------------------------------------------------------------

-- One that is retired can't be chosen anymore. Records that have it keep it.
CREATE TABLE course (
    id          INTEGER PRIMARY KEY,
    name        TEXT    NOT NULL UNIQUE COLLATE NOCASE CHECK (length(trim(name)) > 0),  -- BS IT
    full_name   TEXT,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    retired     INTEGER NOT NULL DEFAULT 0 CHECK (retired IN (0, 1))
) STRICT;

CREATE TABLE track (
    id          INTEGER PRIMARY KEY,
    course_id   INTEGER NOT NULL REFERENCES course(id),
    name        TEXT    NOT NULL COLLATE NOCASE CHECK (length(trim(name)) > 0),
    sort_order  INTEGER NOT NULL DEFAULT 0,
    retired     INTEGER NOT NULL DEFAULT 0 CHECK (retired IN (0, 1)),
    UNIQUE (course_id, name)
) STRICT;

CREATE TRIGGER track_course_fixed
BEFORE UPDATE OF course_id ON track
WHEN NEW.course_id IS NOT OLD.course_id
BEGIN
    SELECT RAISE(ABORT, 'a track cannot move to another course');
END;

-- The old free-text `track` column stays for what was typed before there was
-- a list. It is cleared once the text is matched to a course or a track.
ALTER TABLE member ADD COLUMN course_id INTEGER REFERENCES course(id);
ALTER TABLE member ADD COLUMN track_id  INTEGER REFERENCES track(id);
-- As of that semester, like the year level.
ALTER TABLE enrollment ADD COLUMN course_id INTEGER REFERENCES course(id);
ALTER TABLE enrollment ADD COLUMN track_id  INTEGER REFERENCES track(id);

CREATE TRIGGER member_track_insert BEFORE INSERT ON member
WHEN NEW.track_id IS NOT NULL
 AND NEW.course_id IS NOT (SELECT course_id FROM track WHERE id = NEW.track_id)
BEGIN SELECT RAISE(ABORT, 'the track belongs to another course'); END;
CREATE TRIGGER member_track_update BEFORE UPDATE OF course_id, track_id ON member
WHEN NEW.track_id IS NOT NULL
 AND NEW.course_id IS NOT (SELECT course_id FROM track WHERE id = NEW.track_id)
BEGIN SELECT RAISE(ABORT, 'the track belongs to another course'); END;
CREATE TRIGGER enrollment_track_insert BEFORE INSERT ON enrollment
WHEN NEW.track_id IS NOT NULL
 AND NEW.course_id IS NOT (SELECT course_id FROM track WHERE id = NEW.track_id)
BEGIN SELECT RAISE(ABORT, 'the track belongs to another course'); END;
CREATE TRIGGER enrollment_track_update BEFORE UPDATE OF course_id, track_id ON enrollment
WHEN NEW.track_id IS NOT NULL
 AND NEW.course_id IS NOT (SELECT course_id FROM track WHERE id = NEW.track_id)
BEGIN SELECT RAISE(ABORT, 'the track belongs to another course'); END;

-- ---------------------------------------------------------------------------
-- Members' personal information (RA 10173)
-- ---------------------------------------------------------------------------

-- Who members ask about their data, and how many years it is kept after a
-- member's last record. Nothing can be removed until that is set.
ALTER TABLE org ADD COLUMN privacy_contact TEXT;
ALTER TABLE org ADD COLUMN retention_years INTEGER
    CHECK (retention_years IS NULL OR retention_years BETWEEN 0 AND 50);

INSERT INTO doc_type (code, name, pattern, reset_period)
SELECT n.code, n.name, d.pattern, d.reset_period
  FROM (SELECT 'MD' AS code, 'Member Data' AS name
        UNION ALL SELECT 'MPN', 'Member Privacy Notice') n
  JOIN doc_type d ON d.code = 'DV';

-- When a member's details are removed, the notes, clearances and statements
-- issued to them lose the name and the PDF. That can happen once to a
-- document, and changes nothing else about it.
ALTER TABLE document ADD COLUMN redacted_at TEXT;

DROP TRIGGER document_locked;
CREATE TRIGGER document_locked
BEFORE UPDATE ON document
WHEN NEW.redacted_at IS OLD.redacted_at
 AND (OLD.status = 'void'
  OR OLD.redacted_at IS NOT NULL AND NEW.pdf_attachment_id IS NOT NULL
  OR NEW.doc_type IS NOT OLD.doc_type
  OR NEW.number IS NOT OLD.number
  OR NEW.period_key IS NOT OLD.period_key
  OR NEW.seq IS NOT OLD.seq
  OR NEW.issued_on IS NOT OLD.issued_on
  OR NEW.replaces_document_id IS NOT OLD.replaces_document_id
  OR NEW.data_json IS NOT OLD.data_json
  OR NEW.template_pack IS NOT OLD.template_pack
  OR NEW.template_version IS NOT OLD.template_version
  OR NEW.created_at IS NOT OLD.created_at
  OR (OLD.pdf_attachment_id IS NOT NULL AND NEW.pdf_attachment_id IS NOT OLD.pdf_attachment_id))
BEGIN
    SELECT RAISE(ABORT, 'issued documents are locked; void and reissue instead');
END;

CREATE TRIGGER document_redacted_once
BEFORE UPDATE ON document
WHEN NEW.redacted_at IS NOT OLD.redacted_at
 AND (OLD.redacted_at IS NOT NULL
  OR NEW.pdf_attachment_id IS NOT NULL
  OR NEW.doc_type NOT IN ('PN', 'PNF', 'FC', 'SA')
  OR NEW.doc_type IS NOT OLD.doc_type
  OR NEW.number IS NOT OLD.number
  OR NEW.period_key IS NOT OLD.period_key
  OR NEW.seq IS NOT OLD.seq
  OR NEW.issued_on IS NOT OLD.issued_on
  OR NEW.status IS NOT OLD.status
  OR NEW.voided_on IS NOT OLD.voided_on
  OR NEW.void_reason IS NOT OLD.void_reason
  OR NEW.replaces_document_id IS NOT OLD.replaces_document_id
  OR NEW.template_pack IS NOT OLD.template_pack
  OR NEW.template_version IS NOT OLD.template_version
  OR NEW.created_at IS NOT OLD.created_at)
BEGIN
    SELECT RAISE(ABORT, 'only the personal details of a member can be taken out of a document, once');
END;

-- Removing details can't be undone, and the row can't be given to someone else.
CREATE TRIGGER member_removed_is_final
BEFORE UPDATE ON member
WHEN OLD.anonymized_at IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'the details of this member were removed and cannot change');
END;
