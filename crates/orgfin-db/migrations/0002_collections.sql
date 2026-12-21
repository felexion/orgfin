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
--   promissory  -> remaining fee parts if on time, Overdue Promissory fund if late
--   fines       -> income_category_split (JITS: Fines Fund)
--   other       -> income_category_split (JITS: Income Fund)
CREATE TABLE income_category (
    id          INTEGER PRIMARY KEY,
    code        TEXT    NOT NULL UNIQUE,
    name        TEXT    NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('enrollment', 'promissory', 'fines', 'other')),
    sort_order  INTEGER NOT NULL DEFAULT 0,
    active      INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

-- Split rule for 'fines' and 'other' categories. Shares sum to 10000 (checked
-- in Rust); the last fund takes any leftover centavo.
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
-- enrollment uses it (checked in Rust), so pro rata never shifts under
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
    collectors         TEXT,   -- names as printed on the SOC
    soc_document_id    INTEGER UNIQUE REFERENCES document(id),
    CHECK (closed_at IS NULL OR counted_cash IS NOT NULL)
) STRICT;

CREATE UNIQUE INDEX enrollment_session_one_open ON enrollment_session (semester_id) WHERE closed_at IS NULL;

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

-- What the member was charged: the mandatory fee plus optional items taken.
-- amount is a snapshot of the item's total at enrollment.
CREATE TABLE enrollment_charge (
    enrollment_id  INTEGER NOT NULL REFERENCES enrollment(id),
    fee_item_id    INTEGER NOT NULL REFERENCES fee_item(id),
    amount         INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (enrollment_id, fee_item_id)
) STRICT, WITHOUT ROWID;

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
    amount           INTEGER NOT NULL CHECK (amount > 0),
    waived_reason    TEXT,
    UNIQUE (fine_event_id, member_id),
    CHECK (missed_sign_in + missed_sign_out > 0)
) STRICT;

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
    serial           INTEGER,   -- numeric part of receipt_no, for gap detection
    receipt_date     TEXT    NOT NULL CHECK (date(receipt_date) IS receipt_date),
    status           TEXT    NOT NULL DEFAULT 'used' CHECK (status IN ('used', 'void')),
    payer_member_id  INTEGER REFERENCES member(id),
    payer_name       TEXT    NOT NULL,
    received_by      TEXT,
    session_id       INTEGER REFERENCES enrollment_session(id),
    entry_id         INTEGER UNIQUE REFERENCES journal_entry(id),
    created_at       TEXT    NOT NULL,
    CHECK ((status = 'void') = (entry_id IS NULL))
) STRICT;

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
    CHECK ((enrollment_id IS NOT NULL) + (promissory_note_id IS NOT NULL) + (fine_id IS NOT NULL) = 1)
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
