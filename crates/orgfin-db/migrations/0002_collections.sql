-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 2: members, income categories, the semester fee
-- schedule, enrollment ledger, collection receipts, payments, promissory
-- notes and fines.
--
-- Pro rata splits are computed in TypeScript. Rust checks that the lines of
-- each payment sum exactly to the payment and that every entry balances.

-- Promissory note policy is a per-semester snapshot, copied forward when a
-- semester is created. JITS default: Res. No. 25-11, s. 2025-2026.
ALTER TABLE semester ADD COLUMN expected_members INTEGER
    CHECK (expected_members IS NULL OR expected_members > 0);
ALTER TABLE semester ADD COLUMN pn_cap_bp INTEGER NOT NULL DEFAULT 1000
    CHECK (pn_cap_bp BETWEEN 0 AND 10000);
ALTER TABLE semester ADD COLUMN pn_min_payment_bp INTEGER NOT NULL DEFAULT 4000
    CHECK (pn_min_payment_bp BETWEEN 0 AND 10000);
ALTER TABLE semester ADD COLUMN pn_term_months INTEGER NOT NULL DEFAULT 1
    CHECK (pn_term_months > 0);
ALTER TABLE semester ADD COLUMN pn_policy_ref TEXT;

-- ---------------------------------------------------------------------------
-- Members (RA 10173: only what collections and the debt ledger need)
-- ---------------------------------------------------------------------------

CREATE TABLE member (
    id             INTEGER PRIMARY KEY,
    student_id     TEXT UNIQUE,   -- NULL allowed for spreadsheet imports
    last_name      TEXT NOT NULL CHECK (length(trim(last_name)) > 0),
    first_name     TEXT NOT NULL,
    middle_name    TEXT,
    suffix         TEXT,
    year_level     TEXT CHECK (year_level IN ('1', '2', '3', '4', 'irregular')),
    track          TEXT,
    created_at     TEXT NOT NULL,
    anonymized_at  TEXT          -- personal fields blanked after retention; amounts stay
) STRICT;

CREATE INDEX member_name ON member (last_name, first_name);

-- ---------------------------------------------------------------------------
-- Income categories (rows of the Statement of Cash Flows)
-- ---------------------------------------------------------------------------

-- kind decides the fund routing:
--   enrollment  -> pro rata over the member's fee parts
--   promissory  -> remaining fee parts if on time, role 'overdue_promissory' fund if late
--   fines       -> the fund with role 'fines' (paid against fine records)
--   other       -> income_category_split (JITS: Income Fund)
--   manual      -> no rule: the treasurer types the fund split per entry
CREATE TABLE income_category (
    id          INTEGER PRIMARY KEY,
    code        TEXT    NOT NULL UNIQUE,
    name        TEXT    NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('enrollment', 'promissory', 'fines', 'other', 'manual')),
    sort_order  INTEGER NOT NULL DEFAULT 0,
    active      INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

-- Split rule for 'other' categories. Shares sum to 10000 (checked in Rust
-- when income is posted); the last fund takes any leftover centavo.
CREATE TABLE income_category_split (
    category_id       INTEGER NOT NULL REFERENCES income_category(id),
    fund_template_id  INTEGER NOT NULL REFERENCES fund_template(id),
    share_bp          INTEGER NOT NULL CHECK (share_bp BETWEEN 1 AND 10000),
    sort_order        INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (category_id, fund_template_id)
) STRICT, WITHOUT ROWID;

ALTER TABLE journal_entry ADD COLUMN income_category_id INTEGER REFERENCES income_category(id);

-- ---------------------------------------------------------------------------
-- Fee schedule: item -> fund parts -> named activities
-- ---------------------------------------------------------------------------
-- 1st sem 2026-2027: 'Department Fee' PHP 650 over six funds (mandatory) and
-- 'Department T-Shirt' PHP 350 (optional). The schedule is locked once any
-- enrollment uses it (triggers below), so pro rata never shifts under
-- payments already split.

CREATE TABLE fee_item (
    id           INTEGER PRIMARY KEY,
    semester_id  INTEGER NOT NULL REFERENCES semester(id),
    name         TEXT    NOT NULL,
    optional     INTEGER NOT NULL DEFAULT 0 CHECK (optional IN (0, 1)),
    sort_order   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (semester_id, name)
) STRICT;

CREATE TABLE fee_part (
    id           INTEGER PRIMARY KEY,
    fee_item_id  INTEGER NOT NULL REFERENCES fee_item(id),
    fund_id      INTEGER NOT NULL REFERENCES fund(id),
    amount       INTEGER NOT NULL CHECK (amount > 0),
    sort_order   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (fee_item_id, fund_id)
) STRICT;

-- Inside a fund part, the per-member amount for each activity (PHP 150 of the
-- Student Activities PHP 215 for the Acquaintance Party). Informational: the
-- development plan is what allocates spending.
CREATE TABLE fee_activity (
    id           INTEGER PRIMARY KEY,
    fee_part_id  INTEGER NOT NULL REFERENCES fee_part(id),
    name         TEXT    NOT NULL,
    rate         INTEGER NOT NULL CHECK (rate > 0),
    sort_order   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (fee_part_id, name)
) STRICT;

ALTER TABLE project ADD COLUMN fee_activity_id INTEGER REFERENCES fee_activity(id);

-- ---------------------------------------------------------------------------
-- Enrollment ledger
-- ---------------------------------------------------------------------------

CREATE TABLE enrollment_session (
    id                 INTEGER PRIMARY KEY,
    semester_id        INTEGER NOT NULL REFERENCES semester(id),
    opened_at          TEXT    NOT NULL,
    closed_at          TEXT,
    first_receipt_no   TEXT,
    opening_cash       INTEGER NOT NULL DEFAULT 0 CHECK (opening_cash >= 0),
    counted_cash       INTEGER CHECK (counted_cash IS NULL OR counted_cash >= 0),
    soc_document_id    INTEGER UNIQUE REFERENCES document(id),
    CHECK (closed_at IS NULL OR counted_cash IS NOT NULL)
) STRICT;

CREATE UNIQUE INDEX enrollment_session_one_open ON enrollment_session (semester_id) WHERE closed_at IS NULL;

-- Officers at the table, as printed on the Summary of Collection.
CREATE TABLE enrollment_session_collector (
    session_id  INTEGER NOT NULL REFERENCES enrollment_session(id),
    position    INTEGER NOT NULL CHECK (position > 0),
    name        TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    PRIMARY KEY (session_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE enrollment (
    id           INTEGER PRIMARY KEY,
    semester_id  INTEGER NOT NULL REFERENCES semester(id),
    member_id    INTEGER NOT NULL REFERENCES member(id),
    year_level   TEXT    CHECK (year_level IN ('1', '2', '3', '4', 'irregular')),  -- as of this semester
    track        TEXT,
    enrolled_on  TEXT    NOT NULL CHECK (date(enrolled_on) IS enrolled_on),
    session_id   INTEGER REFERENCES enrollment_session(id),
    UNIQUE (semester_id, member_id)
) STRICT;

-- semester_id is needed for enrollments outside a session; with a session it
-- must agree with the session's semester.
CREATE TRIGGER enrollment_session_semester
BEFORE INSERT ON enrollment
WHEN NEW.session_id IS NOT NULL
 AND NEW.semester_id IS NOT (SELECT semester_id FROM enrollment_session WHERE id = NEW.session_id)
BEGIN
    SELECT RAISE(ABORT, 'enrollment semester differs from its session');
END;

CREATE TRIGGER enrollment_keys_fixed
BEFORE UPDATE OF semester_id, member_id, session_id ON enrollment
BEGIN
    SELECT RAISE(ABORT, 'an enrollment cannot move to another semester, member or session');
END;

-- What the member was charged: the mandatory fee plus optional items taken.
-- amount is a snapshot of the item's total at enrollment.
CREATE TABLE enrollment_charge (
    enrollment_id  INTEGER NOT NULL REFERENCES enrollment(id),
    fee_item_id    INTEGER NOT NULL REFERENCES fee_item(id),
    amount         INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (enrollment_id, fee_item_id)
) STRICT, WITHOUT ROWID;

-- The fee schedule locks once any enrollment is charged an item, so money
-- already split pro rata never shifts.
CREATE TRIGGER fee_item_locked
BEFORE UPDATE ON fee_item
WHEN EXISTS (SELECT 1 FROM enrollment_charge WHERE fee_item_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'fee schedule is in use and locked');
END;

CREATE TRIGGER fee_item_no_delete_in_use
BEFORE DELETE ON fee_item
WHEN EXISTS (SELECT 1 FROM enrollment_charge WHERE fee_item_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'fee schedule is in use and locked');
END;

CREATE TRIGGER fee_part_locked_insert
BEFORE INSERT ON fee_part
WHEN EXISTS (SELECT 1 FROM enrollment_charge WHERE fee_item_id = NEW.fee_item_id)
BEGIN
    SELECT RAISE(ABORT, 'fee schedule is in use and locked');
END;

CREATE TRIGGER fee_part_locked_update
BEFORE UPDATE ON fee_part
WHEN EXISTS (SELECT 1 FROM enrollment_charge WHERE fee_item_id IN (OLD.fee_item_id, NEW.fee_item_id))
BEGIN
    SELECT RAISE(ABORT, 'fee schedule is in use and locked');
END;

CREATE TRIGGER fee_part_locked_delete
BEFORE DELETE ON fee_part
WHEN EXISTS (SELECT 1 FROM enrollment_charge WHERE fee_item_id = OLD.fee_item_id)
BEGIN
    SELECT RAISE(ABORT, 'fee schedule is in use and locked');
END;

-- A charge snapshots the item's total at the time.
CREATE TRIGGER enrollment_charge_amount
BEFORE INSERT ON enrollment_charge
WHEN NEW.amount IS NOT (SELECT SUM(amount) FROM fee_part WHERE fee_item_id = NEW.fee_item_id)
BEGIN
    SELECT RAISE(ABORT, 'charge amount must equal the fee item total');
END;

-- A charge is a snapshot: never edited, and dropped only before any payment
-- (pro rata splits already posted depend on it).
CREATE TRIGGER enrollment_charge_no_update
BEFORE UPDATE ON enrollment_charge
BEGIN
    SELECT RAISE(ABORT, 'an enrollment charge cannot be changed; remove it before any payment');
END;

-- ---------------------------------------------------------------------------
-- Fines
-- ---------------------------------------------------------------------------

CREATE TABLE fine_event (
    id            INTEGER PRIMARY KEY,
    semester_id   INTEGER NOT NULL REFERENCES semester(id),
    name          TEXT    NOT NULL,
    held_on       TEXT    NOT NULL CHECK (date(held_on) IS held_on),
    applies_to    TEXT    NOT NULL DEFAULT 'members' CHECK (applies_to IN ('members', 'officers')),
    rate_per_miss INTEGER NOT NULL DEFAULT 5000 CHECK (rate_per_miss > 0)
) STRICT;

CREATE TABLE fine (
    id               INTEGER PRIMARY KEY,
    fine_event_id    INTEGER NOT NULL REFERENCES fine_event(id),
    member_id        INTEGER NOT NULL REFERENCES member(id),
    missed_sign_in   INTEGER NOT NULL DEFAULT 0 CHECK (missed_sign_in IN (0, 1)),
    missed_sign_out  INTEGER NOT NULL DEFAULT 0 CHECK (missed_sign_out IN (0, 1)),
    waived_reason    TEXT,
    UNIQUE (fine_event_id, member_id),
    CHECK (missed_sign_in + missed_sign_out > 0)
) STRICT;

-- The amount is derived, never stored.
CREATE VIEW fine_due AS
SELECT f.id AS fine_id, f.member_id, e.semester_id,
       CASE WHEN f.waived_reason IS NOT NULL THEN 0
            ELSE (f.missed_sign_in + f.missed_sign_out) * e.rate_per_miss END AS amount
FROM fine f JOIN fine_event e ON e.id = f.fine_event_id;

-- Changing the rate after fines exist would silently change what members owe.
CREATE TRIGGER fine_event_rate_locked
BEFORE UPDATE OF rate_per_miss ON fine_event
WHEN EXISTS (SELECT 1 FROM fine WHERE fine_event_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'fines already exist for this event; its rate is locked');
END;

-- ---------------------------------------------------------------------------
-- Promissory notes
-- ---------------------------------------------------------------------------
-- Paid in full in one payment, no installments, never expire. A payment after
-- due_on goes to the current semester's Overdue Promissory Payment Fund.

CREATE TABLE promissory_note (
    id                  INTEGER PRIMARY KEY,
    member_id           INTEGER NOT NULL REFERENCES member(id),
    semester_id         INTEGER NOT NULL REFERENCES semester(id),
    kind                TEXT    NOT NULL CHECK (kind IN ('fee', 'fines')),
    enrollment_id       INTEGER REFERENCES enrollment(id),
    amount              INTEGER NOT NULL CHECK (amount > 0),
    issued_on           TEXT    NOT NULL CHECK (date(issued_on) IS issued_on),
    due_on              TEXT    NOT NULL CHECK (date(due_on) IS due_on),
    reason              TEXT    CHECK (reason IN ('hardship', 'pending_disbursement', 'emergency')),
    explanation         TEXT,
    documents_verified  INTEGER NOT NULL DEFAULT 0 CHECK (documents_verified IN (0, 1)),
    approved_by         TEXT,
    document_id         INTEGER UNIQUE REFERENCES document(id),
    status              TEXT    NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'paid', 'void')),
    -- Imported from the spreadsheet ledger: no fee-part detail, so on-time
    -- payments route by component (see docs/schema.md).
    imported            INTEGER NOT NULL DEFAULT 0 CHECK (imported IN (0, 1)),
    import_fee_amount   INTEGER CHECK (import_fee_amount IS NULL OR import_fee_amount >= 0),
    import_shirt_amount INTEGER CHECK (import_shirt_amount IS NULL OR import_shirt_amount >= 0),
    import_fines_amount INTEGER CHECK (import_fines_amount IS NULL OR import_fines_amount >= 0),
    import_reference    TEXT,
    created_at          TEXT    NOT NULL,
    CHECK (due_on >= issued_on),
    CHECK (imported = 1 OR kind = 'fines' OR enrollment_id IS NOT NULL),
    CHECK (imported = 1 OR reason IS NOT NULL)
) STRICT;

-- member_id and semester_id are needed for fines notes and imported notes,
-- which have no enrollment, and for the one-open-note index below. On a fee
-- note they must agree with the enrollment.
CREATE TRIGGER promissory_note_matches_enrollment
BEFORE INSERT ON promissory_note
WHEN NEW.enrollment_id IS NOT NULL
 AND (NEW.member_id   IS NOT (SELECT member_id   FROM enrollment WHERE id = NEW.enrollment_id)
   OR NEW.semester_id IS NOT (SELECT semester_id FROM enrollment WHERE id = NEW.enrollment_id))
BEGIN
    SELECT RAISE(ABORT, 'promissory note member or semester differs from its enrollment');
END;

CREATE TRIGGER promissory_note_keys_fixed
BEFORE UPDATE OF member_id, semester_id, enrollment_id, kind, amount ON promissory_note
BEGIN
    SELECT RAISE(ABORT, 'a promissory note cannot change member, semester, enrollment, kind or amount; void it');
END;

-- No new note while one of the same kind is unsettled.
CREATE UNIQUE INDEX promissory_one_open ON promissory_note (member_id, kind) WHERE status = 'open';

-- The fines a fines note covers.
CREATE TABLE promissory_note_fine (
    promissory_note_id  INTEGER NOT NULL REFERENCES promissory_note(id),
    fine_id             INTEGER NOT NULL UNIQUE REFERENCES fine(id),
    PRIMARY KEY (promissory_note_id, fine_id)
) STRICT, WITHOUT ROWID;

-- ---------------------------------------------------------------------------
-- Collections: booklet receipts and payments
-- ---------------------------------------------------------------------------

-- Pre-printed booklet receipts. OrgFin records them; it does not print them.
-- Duplicates and gaps are flagged by the app, not refused, because booklets
-- in the wild do repeat.
CREATE TABLE collection_receipt (
    id               INTEGER PRIMARY KEY,
    semester_id      INTEGER NOT NULL REFERENCES semester(id),
    receipt_no       TEXT    NOT NULL,
    receipt_date     TEXT    NOT NULL CHECK (date(receipt_date) IS receipt_date),
    status           TEXT    NOT NULL DEFAULT 'used' CHECK (status IN ('used', 'void')),
    payer_member_id  INTEGER REFERENCES member(id),
    payer_name       TEXT    NOT NULL,
    received_by      TEXT,
    session_id       INTEGER REFERENCES enrollment_session(id),
    entry_id         INTEGER UNIQUE REFERENCES journal_entry(id),
    -- A corrected collection keeps the paper receipt's number; this row
    -- points at the record it corrects (whose entry was reversed).
    replaces_receipt_id INTEGER UNIQUE REFERENCES collection_receipt(id),
    created_at       TEXT    NOT NULL,
    -- For gap detection; derived from receipt_no, NULL unless it is all digits.
    serial           INTEGER GENERATED ALWAYS AS (
                         CASE WHEN receipt_no <> '' AND receipt_no NOT GLOB '*[^0-9]*'
                              THEN CAST(receipt_no AS INTEGER) END) VIRTUAL,
    CHECK ((status = 'void') = (entry_id IS NULL))
) STRICT;

-- semester_id is needed for voided receipts, which have no entry; otherwise
-- it must agree with the entry and the session.
CREATE TRIGGER collection_receipt_semester
BEFORE INSERT ON collection_receipt
WHEN (NEW.entry_id IS NOT NULL
      AND NEW.semester_id IS NOT (SELECT semester_id FROM journal_entry WHERE id = NEW.entry_id))
  OR (NEW.session_id IS NOT NULL
      AND NEW.semester_id IS NOT (SELECT semester_id FROM enrollment_session WHERE id = NEW.session_id))
BEGIN
    SELECT RAISE(ABORT, 'collection receipt semester differs from its entry or session');
END;

CREATE TRIGGER collection_receipt_keys_fixed
BEFORE UPDATE OF semester_id, entry_id, session_id ON collection_receipt
WHEN NEW.entry_id IS NOT OLD.entry_id
  OR NEW.semester_id IS NOT OLD.semester_id
  OR NEW.session_id IS NOT OLD.session_id
BEGIN
    SELECT RAISE(ABORT, 'a collection receipt cannot change semester, entry or session');
END;

CREATE INDEX collection_receipt_no ON collection_receipt (receipt_no);
CREATE INDEX collection_receipt_serial ON collection_receipt (serial) WHERE serial IS NOT NULL;

-- What a collection pays for. One receipt can pay a fee and a fine.
-- Negative amounts belong to reversal entries.
CREATE TABLE payment (
    id                  INTEGER PRIMARY KEY,
    entry_id            INTEGER NOT NULL REFERENCES journal_entry(id),
    amount              INTEGER NOT NULL CHECK (amount <> 0),
    enrollment_id       INTEGER REFERENCES enrollment(id),
    promissory_note_id  INTEGER REFERENCES promissory_note(id),
    fine_id             INTEGER REFERENCES fine(id),
    -- On a reversal: the payment this one voids (same target, negated amount).
    voids_payment_id    INTEGER UNIQUE REFERENCES payment(id),
    CHECK ((enrollment_id IS NOT NULL) + (promissory_note_id IS NOT NULL) + (fine_id IS NOT NULL) = 1),
    CHECK ((amount < 0) = (voids_payment_id IS NOT NULL))
) STRICT;

CREATE INDEX payment_entry ON payment (entry_id);
CREATE INDEX payment_enrollment ON payment (enrollment_id) WHERE enrollment_id IS NOT NULL;
CREATE INDEX payment_note ON payment (promissory_note_id) WHERE promissory_note_id IS NOT NULL;

CREATE TRIGGER payment_no_update BEFORE UPDATE ON payment
BEGIN SELECT RAISE(ABORT, 'payments are append-only; post a reversal'); END;
CREATE TRIGGER payment_no_delete BEFORE DELETE ON payment
BEGIN SELECT RAISE(ABORT, 'payments are append-only; post a reversal'); END;

-- Journal lines of a collection point at the payment they belong to and, for
-- fee money, the fee part, so the outstanding amount per part is exact.
ALTER TABLE journal_line ADD COLUMN payment_id INTEGER REFERENCES payment(id);
ALTER TABLE journal_line ADD COLUMN fee_part_id INTEGER REFERENCES fee_part(id);

CREATE INDEX journal_line_payment ON journal_line (payment_id) WHERE payment_id IS NOT NULL;
CREATE INDEX journal_line_fee_part ON journal_line (fee_part_id) WHERE fee_part_id IS NOT NULL;

-- fund_id is kept on every line (balances are sums over it); when a fee part
-- is named, the fund must be that part's fund, or, once that part's semester
-- is closed, the current semester's fund made from the same template.
-- Reversal lines are generated copies and exempt.
CREATE TRIGGER journal_line_fee_part_fund
BEFORE INSERT ON journal_line
WHEN NEW.fee_part_id IS NOT NULL
 AND (SELECT kind FROM journal_entry WHERE id = NEW.entry_id) <> 'reversal'
 AND NEW.fund_id IS NOT (SELECT fund_id FROM fee_part WHERE id = NEW.fee_part_id)
 AND NOT EXISTS (SELECT 1 FROM fee_part fp
                   JOIN fund old ON old.id = fp.fund_id
                   JOIN semester s ON s.id = old.semester_id
                   JOIN fund cur ON cur.id = NEW.fund_id
                  WHERE fp.id = NEW.fee_part_id AND s.status = 'closed'
                    AND old.template_id IS NOT NULL AND cur.template_id = old.template_id)
BEGIN
    SELECT RAISE(ABORT, 'journal line fund differs from its fee part''s fund');
END;

-- A line's payment must belong to the same entry.
CREATE TRIGGER journal_line_payment_entry
BEFORE INSERT ON journal_line
WHEN NEW.payment_id IS NOT NULL
 AND NEW.entry_id IS NOT (SELECT entry_id FROM payment WHERE id = NEW.payment_id)
BEGIN
    SELECT RAISE(ABORT, 'journal line payment belongs to another entry');
END;

-- A reversal's mirror. When a reversal entry is inserted, the database writes
-- its payments (each voiding one original payment) and its lines (each the
-- negation of one original line, pointing at the voiding payment). Fund lines
-- of an earlier semester go to this semester's carried-forward fund; the fee
-- part is kept so the enrollment's per-part view nets out.
CREATE TRIGGER journal_entry_reversal_mirror
AFTER INSERT ON journal_entry
WHEN NEW.kind = 'reversal'
BEGIN
    INSERT INTO payment (entry_id, amount, enrollment_id, promissory_note_id, fine_id, voids_payment_id)
    SELECT NEW.id, -amount, enrollment_id, promissory_note_id, fine_id, id
      FROM payment WHERE entry_id = NEW.reverses_entry_id ORDER BY id;
    INSERT INTO journal_line (entry_id, fund_id, location_id, amount, payment_id, fee_part_id)
    SELECT NEW.id,
           CASE WHEN l.fund_id IS NULL OR f.semester_id = NEW.semester_id THEN l.fund_id
                ELSE (SELECT c.fund_id FROM carry_fund c
                       WHERE c.from_semester_id = f.semester_id AND c.to_semester_id = NEW.semester_id) END,
           l.location_id, -l.amount,
           (SELECT v.id FROM payment v WHERE v.voids_payment_id = l.payment_id),
           l.fee_part_id
      FROM journal_line l LEFT JOIN fund f ON f.id = l.fund_id
     WHERE l.entry_id = NEW.reverses_entry_id ORDER BY l.id;
END;

-- Nothing can be added to a reversal beyond its generated mirror.
CREATE TRIGGER journal_line_reversal_generated
BEFORE INSERT ON journal_line
WHEN (SELECT kind FROM journal_entry WHERE id = NEW.entry_id) = 'reversal'
 AND (SELECT COUNT(*) FROM journal_line WHERE entry_id = NEW.entry_id)
     >= (SELECT COUNT(*) FROM journal_line
          WHERE entry_id = (SELECT reverses_entry_id FROM journal_entry WHERE id = NEW.entry_id))
BEGIN
    SELECT RAISE(ABORT, 'a reversal''s lines are generated from the original; nothing can be added');
END;

CREATE TRIGGER payment_reversal_generated
BEFORE INSERT ON payment
WHEN (SELECT kind FROM journal_entry WHERE id = NEW.entry_id) = 'reversal'
 AND (SELECT COUNT(*) FROM payment WHERE entry_id = NEW.entry_id)
     >= (SELECT COUNT(*) FROM payment
          WHERE entry_id = (SELECT reverses_entry_id FROM journal_entry WHERE id = NEW.entry_id))
BEGIN
    SELECT RAISE(ABORT, 'a reversal''s payments are generated from the original; nothing can be added');
END;

-- A voiding payment sits on the reversal of the voided payment's entry and
-- mirrors it exactly.
CREATE TRIGGER payment_void_matches
BEFORE INSERT ON payment
WHEN NEW.voids_payment_id IS NOT NULL
 AND (NEW.entry_id IS NOT (SELECT r.id FROM journal_entry r JOIN payment p ON p.entry_id = r.reverses_entry_id
                            WHERE p.id = NEW.voids_payment_id)
      OR NOT EXISTS (SELECT 1 FROM payment p
                      WHERE p.id = NEW.voids_payment_id AND p.amount = -NEW.amount
                        AND p.enrollment_id IS NEW.enrollment_id
                        AND p.promissory_note_id IS NEW.promissory_note_id
                        AND p.fine_id IS NEW.fine_id))
BEGIN
    SELECT RAISE(ABORT, 'a voiding payment must mirror the payment it voids, on that entry''s reversal');
END;

-- promissory_note.status is kept by the database from its payments: 'paid'
-- once payments reach the amount, back to 'open' if a reversal takes them
-- below it. 'void' only for a note with no payments.
CREATE TRIGGER payment_updates_note_status
AFTER INSERT ON payment
WHEN NEW.promissory_note_id IS NOT NULL
BEGIN
    UPDATE promissory_note
       SET status = CASE WHEN (SELECT SUM(amount) FROM payment WHERE promissory_note_id = NEW.promissory_note_id)
                              >= amount THEN 'paid' ELSE 'open' END
     WHERE id = NEW.promissory_note_id AND status <> 'void';
END;

CREATE TRIGGER promissory_note_status_matches_payments
BEFORE UPDATE OF status ON promissory_note
WHEN (NEW.status = 'paid' AND COALESCE((SELECT SUM(amount) FROM payment WHERE promissory_note_id = OLD.id), 0) < OLD.amount)
  OR (NEW.status = 'open' AND COALESCE((SELECT SUM(amount) FROM payment WHERE promissory_note_id = OLD.id), 0) >= OLD.amount)
  OR (NEW.status = 'void' AND COALESCE((SELECT SUM(amount) FROM payment WHERE promissory_note_id = OLD.id), 0) <> 0)
BEGIN
    SELECT RAISE(ABORT, 'promissory note status must match its payments');
END;

CREATE TRIGGER enrollment_charge_no_delete_after_payment
BEFORE DELETE ON enrollment_charge
WHEN EXISTS (SELECT 1 FROM payment p LEFT JOIN promissory_note n ON n.id = p.promissory_note_id
              WHERE p.enrollment_id = OLD.enrollment_id OR n.enrollment_id = OLD.enrollment_id)
BEGIN
    SELECT RAISE(ABORT, 'an enrollment charge cannot be removed once payments exist');
END;

-- ---------------------------------------------------------------------------
-- Views
-- ---------------------------------------------------------------------------

-- Charged vs paid per enrollment. Payments on a fee note count toward the
-- enrollment it came from, whichever fund they landed in.
CREATE VIEW enrollment_balance AS
SELECT en.id AS enrollment_id, en.semester_id, en.member_id,
       (SELECT COALESCE(SUM(amount), 0) FROM enrollment_charge c WHERE c.enrollment_id = en.id) AS charged,
       (SELECT COALESCE(SUM(p.amount), 0) FROM payment p
         LEFT JOIN promissory_note n ON n.id = p.promissory_note_id
         WHERE p.enrollment_id = en.id OR n.enrollment_id = en.id) AS paid
FROM enrollment en;

-- Paid so far into each fee part of an enrollment (only money that went to
-- the part itself; late note payments go to the Overdue fund instead).
CREATE VIEW enrollment_part_paid AS
SELECT en.id AS enrollment_id, fp.id AS fee_part_id, fp.fund_id, fp.amount AS part_amount,
       (SELECT COALESCE(SUM(l.amount), 0)
          FROM journal_line l
          JOIN payment p ON p.id = l.payment_id
          LEFT JOIN promissory_note n ON n.id = p.promissory_note_id
         WHERE l.fee_part_id = fp.id
           AND (p.enrollment_id = en.id OR n.enrollment_id = en.id)) AS paid
FROM enrollment en
JOIN enrollment_charge c ON c.enrollment_id = en.id
JOIN fee_part fp ON fp.fee_item_id = c.fee_item_id;

-- Booklet receipts with their storno state, for the receipt register and the
-- duplicate-number check (a replacement shares its original's number on
-- purpose and is not a duplicate).
CREATE VIEW collection_receipt_audit AS
SELECT c.id AS receipt_id, c.semester_id, c.receipt_no, c.serial, c.receipt_date, c.payer_name,
       c.entry_id, c.replaces_receipt_id, n.id AS replaced_by_receipt_id,
       r.id AS reversed_by_entry_id,
       CASE WHEN c.status = 'void'  THEN 'void'
            WHEN r.id IS NOT NULL   THEN 'reversed'
            WHEN c.replaces_receipt_id IS NOT NULL THEN 'replacement'
            ELSE 'active' END AS status
FROM collection_receipt c
LEFT JOIN journal_entry r      ON r.reverses_entry_id = c.entry_id
LEFT JOIN collection_receipt n ON n.replaces_receipt_id = c.id;
