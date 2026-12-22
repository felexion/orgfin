-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 1: organization setup, funds and locations, the
-- journal, resolutions and allocations, expenses and documents.
--
-- Conventions
--   * Money is INTEGER centavos. PHP 12,563.10 is 1256310.
--   * Dates are TEXT 'YYYY-MM-DD'; timestamps are TEXT ISO-8601 UTC.
--   * Booleans are INTEGER 0/1.
--   * Balances are never stored. They are sums over journal_line.
--   * The journal, allocations and issued documents are append-only. Triggers
--     below refuse updates and deletes; corrections are reversing entries or
--     voided-and-reissued documents.
--   * Normalized to 3NF. Columns that look redundant are either snapshots of
--     a historical fact (what was printed or charged at the time) or are
--     guarded by a trigger that refuses a mismatch; docs/schema.md lists each.
--   * Invariants that need the whole entry (fund sum = location sum, no
--     negative fund or location, restricted funds) are checked in Rust inside
--     the posting transaction (crate orgfin-db, module ledger).

-- ---------------------------------------------------------------------------
-- Files (logos, letterheads, receipt photos, rendered PDFs)
-- ---------------------------------------------------------------------------

CREATE TABLE attachment (
    id          INTEGER PRIMARY KEY,
    sha256      TEXT    NOT NULL UNIQUE CHECK (length(sha256) = 64),
    file_name   TEXT    NOT NULL,
    mime        TEXT    NOT NULL,
    size_bytes  INTEGER NOT NULL CHECK (size_bytes >= 0),
    rel_path    TEXT    NOT NULL UNIQUE,   -- relative to the app data directory
    created_at  TEXT    NOT NULL
) STRICT;

-- ---------------------------------------------------------------------------
-- Organization and calendar
-- ---------------------------------------------------------------------------

CREATE TABLE org (
    id                   INTEGER PRIMARY KEY CHECK (id = 1),
    name                 TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    short_code           TEXT    NOT NULL CHECK (length(short_code) BETWEEN 1 AND 16
                                                 AND short_code NOT GLOB '*[^A-Z0-9]*'),
    parent_unit          TEXT,             -- department or college line on the letterhead
    institution          TEXT,
    contact              TEXT,
    logo_attachment_id   INTEGER REFERENCES attachment(id),
    contingency_bp       INTEGER NOT NULL DEFAULT 1000 CHECK (contingency_bp BETWEEN 0 AND 10000),
    receipt_due_days     INTEGER NOT NULL DEFAULT 7    CHECK (receipt_due_days >= 0),
    liquidation_due_days INTEGER NOT NULL DEFAULT 15   CHECK (liquidation_due_days >= 0),
    created_at           TEXT    NOT NULL
) STRICT;

CREATE TABLE academic_year (
    id         INTEGER PRIMARY KEY,
    code       TEXT NOT NULL UNIQUE CHECK (code GLOB '[0-9][0-9][0-9][0-9]'),  -- '2627'
    label      TEXT NOT NULL UNIQUE,                                          -- '2026-2027'
    starts_on  TEXT NOT NULL CHECK (date(starts_on) IS starts_on),
    ends_on    TEXT NOT NULL CHECK (date(ends_on) IS ends_on),
    CHECK (starts_on < ends_on)
) STRICT;

-- A semester is the accounting period. 'planned' exists so the next
-- semester's funds can be created before the current one closes: the closing
-- entry moves leftovers into the next semester's funds, then this one closes
-- and the next one opens.
CREATE TABLE semester (
    id                 INTEGER PRIMARY KEY,
    academic_year_id   INTEGER NOT NULL REFERENCES academic_year(id),
    term               TEXT    NOT NULL CHECK (term IN ('1', '2', 'summer')),
    starts_on          TEXT    NOT NULL CHECK (date(starts_on) IS starts_on),
    ends_on            TEXT    NOT NULL CHECK (date(ends_on) IS ends_on),
    enrollment_ends_on TEXT    CHECK (enrollment_ends_on IS NULL OR date(enrollment_ends_on) IS enrollment_ends_on),
    status             TEXT    NOT NULL DEFAULT 'planned' CHECK (status IN ('planned', 'open', 'closed')),
    closed_at          TEXT,
    UNIQUE (academic_year_id, term),
    CHECK (starts_on < ends_on),
    CHECK ((status = 'closed') = (closed_at IS NOT NULL))
) STRICT;

CREATE UNIQUE INDEX semester_one_open ON semester (status) WHERE status = 'open';

CREATE TRIGGER semester_status_forward
BEFORE UPDATE OF status ON semester
WHEN NOT ((OLD.status = 'planned' AND NEW.status IN ('planned', 'open'))
       OR (OLD.status = 'open'    AND NEW.status IN ('open', 'closed'))
       OR (OLD.status = 'closed'  AND NEW.status = 'closed'))
BEGIN
    SELECT RAISE(ABORT, 'semester status only moves planned -> open -> closed');
END;

CREATE TRIGGER semester_closed_is_final
BEFORE UPDATE ON semester
WHEN OLD.status = 'closed'
BEGIN
    SELECT RAISE(ABORT, 'a closed semester cannot be changed');
END;

-- ---------------------------------------------------------------------------
-- Officers. Role keys are fixed because documents look them up; titles are
-- configurable. A new term means a new roster, never edited history.
-- ---------------------------------------------------------------------------

CREATE TABLE officer_role (
    key         TEXT    PRIMARY KEY CHECK (key GLOB '[a-z]*'),
    title       TEXT    NOT NULL,
    sort_order  INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;

INSERT INTO officer_role (key, title, sort_order) VALUES
    ('treasurer',           'Treasurer',           1),
    ('associate_treasurer', 'Associate Treasurer', 2),
    ('president',           'President',           3),
    ('auditor',             'Auditor',             4),
    ('adviser',             'Adviser',             5);

CREATE TABLE officer (
    id               INTEGER PRIMARY KEY,
    academic_year_id INTEGER NOT NULL REFERENCES academic_year(id),
    role_key         TEXT    NOT NULL REFERENCES officer_role(key),
    full_name        TEXT    NOT NULL CHECK (length(trim(full_name)) > 0),
    printed_title    TEXT,   -- overrides officer_role.title on documents
    UNIQUE (academic_year_id, role_key)
) STRICT;

-- ---------------------------------------------------------------------------
-- Funds (what money is for) and locations (where it sits)
-- ---------------------------------------------------------------------------

-- Org-level list that each new semester's funds are created from.
CREATE TABLE fund_template (
    id          INTEGER PRIMARY KEY,
    code        TEXT    NOT NULL UNIQUE CHECK (code GLOB '[A-Z]*' AND code NOT GLOB '*[^A-Z0-9_]*'),
    name        TEXT    NOT NULL,
    role        TEXT    CHECK (role IN ('previous_administration', 'previous_semester', 'overdue_promissory',
                                     'fines', 'tshirt')),
    restricted  INTEGER NOT NULL DEFAULT 0 CHECK (restricted IN (0, 1)),
    sort_order  INTEGER NOT NULL DEFAULT 0,
    active      INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

CREATE UNIQUE INDEX fund_template_role ON fund_template (role) WHERE role IS NOT NULL;

-- Funds are recreated every semester.
CREATE TABLE fund (
    id           INTEGER PRIMARY KEY,
    semester_id  INTEGER NOT NULL REFERENCES semester(id),
    template_id  INTEGER REFERENCES fund_template(id),
    code         TEXT    NOT NULL,
    name         TEXT    NOT NULL,
    role         TEXT    CHECK (role IN ('previous_administration', 'previous_semester', 'overdue_promissory',
                                     'fines', 'tshirt')),
    restricted   INTEGER NOT NULL DEFAULT 0 CHECK (restricted IN (0, 1)),
    sort_order   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (semester_id, code)
) STRICT;

CREATE UNIQUE INDEX fund_role_per_semester ON fund (semester_id, role) WHERE role IS NOT NULL;

CREATE TABLE location (
    id           INTEGER PRIMARY KEY,
    kind         TEXT    NOT NULL CHECK (kind IN ('bank', 'cash_on_hand', 'petty_cash')),
    name         TEXT    NOT NULL UNIQUE,
    bank_name    TEXT,
    account_ref  TEXT,   -- last digits only; the full number is not needed
    active       INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    sort_order   INTEGER NOT NULL DEFAULT 0,
    CHECK (kind = 'bank' OR (bank_name IS NULL AND account_ref IS NULL))
) STRICT;

CREATE UNIQUE INDEX location_single_cash ON location (kind) WHERE kind IN ('cash_on_hand', 'petty_cash');

-- ---------------------------------------------------------------------------
-- Documents and numbering
-- ---------------------------------------------------------------------------

-- Pattern tokens: {org} {doc} {ay} {yyyy} {yy} {seq} {seq:N} (zero-padded to N).
CREATE TABLE doc_type (
    code          TEXT PRIMARY KEY CHECK (code GLOB '[A-Z]*' AND code NOT GLOB '*[^A-Z]*'),
    name          TEXT NOT NULL,
    pattern       TEXT NOT NULL DEFAULT 'ORGFIN-{org}-{doc}-AY{ay}-{seq:3}',
    reset_period  TEXT NOT NULL DEFAULT 'academic_year'
                  CHECK (reset_period IN ('academic_year', 'calendar_year', 'never'))
) STRICT, WITHOUT ROWID;

INSERT INTO doc_type (code, name) VALUES
    ('DV',  'Disbursement Voucher'),
    ('LR',  'Liquidation Report'),
    ('CRR', 'Cash Return Receipt'),
    ('RER', 'Reimbursement Expense Receipt'),
    ('AR',  'Acknowledgement Receipt'),
    ('PCV', 'Petty Cash Voucher'),
    ('PN',  'Promissory Note (Department Fee)'),
    ('PNF', 'Promissory Note (Fines)'),
    ('FC',  'Financial Clearance'),
    ('SOC', 'Summary of Collection'),
    ('SCF', 'Statement of Cash Flows'),
    ('DP',  'Development Plan');

CREATE TABLE doc_sequence (
    doc_type    TEXT    NOT NULL REFERENCES doc_type(code),
    period_key  TEXT    NOT NULL,    -- '2627', '2026' or 'all'
    last_value  INTEGER NOT NULL CHECK (last_value >= 0),
    PRIMARY KEY (doc_type, period_key)
) STRICT, WITHOUT ROWID;

CREATE TABLE document (
    id                    INTEGER PRIMARY KEY,
    doc_type              TEXT    NOT NULL REFERENCES doc_type(code),
    number                TEXT    NOT NULL UNIQUE,
    period_key            TEXT    NOT NULL,
    seq                   INTEGER NOT NULL CHECK (seq > 0),
    issued_on             TEXT    NOT NULL CHECK (date(issued_on) IS issued_on),
    status                TEXT    NOT NULL DEFAULT 'issued' CHECK (status IN ('issued', 'void')),
    voided_on             TEXT    CHECK (voided_on IS NULL OR date(voided_on) IS voided_on),
    void_reason           TEXT,
    replaces_document_id  INTEGER UNIQUE REFERENCES document(id),
    data_json             TEXT    NOT NULL CHECK (json_valid(data_json)),  -- snapshot incl. signatories
    template_pack         TEXT    NOT NULL,
    template_version      TEXT    NOT NULL,
    pdf_attachment_id     INTEGER REFERENCES attachment(id),
    created_at            TEXT    NOT NULL,
    UNIQUE (doc_type, period_key, seq),
    CHECK ((status = 'void') = (voided_on IS NOT NULL))
) STRICT;

-- An issued document may only be voided, or get its PDF attached once.
CREATE TRIGGER document_locked
BEFORE UPDATE ON document
WHEN OLD.status = 'void'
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
  OR (OLD.pdf_attachment_id IS NOT NULL AND NEW.pdf_attachment_id IS NOT OLD.pdf_attachment_id)
BEGIN
    SELECT RAISE(ABORT, 'issued documents are locked; void and reissue instead');
END;

CREATE TRIGGER document_no_delete
BEFORE DELETE ON document
BEGIN
    SELECT RAISE(ABORT, 'documents are never deleted; void instead');
END;

-- Paper and letterhead. doc_type NULL is the org default.
CREATE TABLE page_setup (
    id                        INTEGER PRIMARY KEY,
    doc_type                  TEXT    REFERENCES doc_type(code),
    paper                     TEXT    NOT NULL DEFAULT 'a4' CHECK (paper IN ('a4', 'letter', 'long')),
    half_page                 INTEGER NOT NULL DEFAULT 0 CHECK (half_page IN (0, 1)),
    margin_top_mm             INTEGER NOT NULL DEFAULT 20 CHECK (margin_top_mm >= 0),
    margin_bottom_mm          INTEGER NOT NULL DEFAULT 20 CHECK (margin_bottom_mm >= 0),
    margin_left_mm            INTEGER NOT NULL DEFAULT 20 CHECK (margin_left_mm >= 0),
    margin_right_mm           INTEGER NOT NULL DEFAULT 20 CHECK (margin_right_mm >= 0),
    header_attachment_id      INTEGER REFERENCES attachment(id),
    footer_attachment_id      INTEGER REFERENCES attachment(id),
    background_attachment_id  INTEGER REFERENCES attachment(id)
) STRICT;

CREATE UNIQUE INDEX page_setup_one_per_type ON page_setup (ifnull(doc_type, ''));

-- ---------------------------------------------------------------------------
-- Resolutions, development plan, projects, allocations
-- ---------------------------------------------------------------------------

-- Entered by hand (OrgSec is a separate app). Number as printed: '47', '25-11'.
CREATE TABLE resolution (
    id                INTEGER PRIMARY KEY,
    academic_year_id  INTEGER NOT NULL REFERENCES academic_year(id),
    number            TEXT    NOT NULL CHECK (length(trim(number)) > 0),
    title             TEXT    NOT NULL,
    adopted_on        TEXT    NOT NULL CHECK (date(adopted_on) IS adopted_on),
    -- The sponsor is the default payee/proponent of the expense the
    -- resolution releases, including purchases with no project proposal.
    sponsor_name      TEXT,
    sponsor_position  TEXT,
    notes             TEXT,
    UNIQUE (academic_year_id, number)
) STRICT;

-- A resolution that explicitly authorizes drawing on a restricted fund.
CREATE TABLE resolution_authorized_fund (
    resolution_id  INTEGER NOT NULL REFERENCES resolution(id),
    fund_id        INTEGER NOT NULL REFERENCES fund(id),
    PRIMARY KEY (resolution_id, fund_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE dev_plan (
    id           INTEGER PRIMARY KEY,
    semester_id  INTEGER NOT NULL UNIQUE REFERENCES semester(id),
    adopted_on   TEXT    CHECK (adopted_on IS NULL OR date(adopted_on) IS adopted_on),
    notes        TEXT
) STRICT;

CREATE TABLE committee (
    id           INTEGER PRIMARY KEY,
    semester_id  INTEGER NOT NULL REFERENCES semester(id),
    name         TEXT    NOT NULL,
    sort_order   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (semester_id, name)
) STRICT;

-- An activity on the development plan (planned = 1) or added later by
-- resolution (planned = 0), or the petty cash fund. A purchase with no
-- project proposal (receipt booklets) is still a project row, with only a
-- name; proposal_no and the proponent stay NULL.
CREATE TABLE project (
    id                  INTEGER PRIMARY KEY,
    semester_id         INTEGER NOT NULL REFERENCES semester(id),
    committee_id        INTEGER REFERENCES committee(id),
    kind                TEXT    NOT NULL DEFAULT 'activity' CHECK (kind IN ('activity', 'petty_cash')),
    name                TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    planned             INTEGER NOT NULL DEFAULT 1 CHECK (planned IN (0, 1)),
    default_fund_id     INTEGER REFERENCES fund(id),
    proposal_no         TEXT,
    proponent_name      TEXT,
    proponent_position  TEXT,
    starts_on           TEXT    CHECK (starts_on IS NULL OR date(starts_on) IS starts_on),
    ends_on             TEXT    CHECK (ends_on IS NULL OR date(ends_on) IS ends_on),
    created_at          TEXT    NOT NULL
) STRICT;

-- Adopted budget lines (amended on the floor). Contingency is computed from
-- org.contingency_bp, never typed.
CREATE TABLE project_budget_line (
    id              INTEGER PRIMARY KEY,
    project_id      INTEGER NOT NULL REFERENCES project(id),
    line_no         INTEGER NOT NULL CHECK (line_no > 0),
    particulars     TEXT    NOT NULL,
    quantity_milli  INTEGER CHECK (quantity_milli IS NULL OR quantity_milli > 0),  -- 1.5 pcs = 1500
    unit_cost       INTEGER CHECK (unit_cost IS NULL OR unit_cost >= 0),
    amount          INTEGER NOT NULL CHECK (amount >= 0),
    UNIQUE (project_id, line_no)
) STRICT;

-- Earmarks inside a fund. Not cash: a fund's unallocated balance is its cash
-- minus what remains allocated to projects (see view fund_allocation).
CREATE TABLE allocation_entry (
    id             INTEGER PRIMARY KEY,
    semester_id    INTEGER NOT NULL REFERENCES semester(id),
    -- closeout: automatic when an expense closes; returns what the project
    -- did not spend to its fund's unallocated balance. Needs no resolution.
    kind           TEXT    NOT NULL CHECK (kind IN ('dev_plan', 'allocate', 'reallocate', 'petty_cash',
                                                    'closeout', 'reversal')),
    entry_date     TEXT    NOT NULL CHECK (date(entry_date) IS entry_date),
    resolution_id  INTEGER REFERENCES resolution(id),
    dev_plan_id    INTEGER REFERENCES dev_plan(id),
    reverses_id    INTEGER UNIQUE REFERENCES allocation_entry(id),
    memo           TEXT,
    created_at     TEXT    NOT NULL,
    CHECK ((kind = 'dev_plan') = (dev_plan_id IS NOT NULL)),
    CHECK (kind IN ('dev_plan', 'closeout', 'reversal') OR resolution_id IS NOT NULL),
    CHECK ((kind = 'reversal') = (reverses_id IS NOT NULL))
) STRICT;

-- Positive = allocate to the project, negative = return to unallocated.
-- A multi-fund allocation (Res. 47) is one entry with one line per fund.
CREATE TABLE allocation_line (
    id          INTEGER PRIMARY KEY,
    entry_id    INTEGER NOT NULL REFERENCES allocation_entry(id),
    project_id  INTEGER NOT NULL REFERENCES project(id),
    fund_id     INTEGER NOT NULL REFERENCES fund(id),
    amount      INTEGER NOT NULL CHECK (amount <> 0)
) STRICT;

CREATE INDEX allocation_line_entry ON allocation_line (entry_id);
CREATE INDEX allocation_line_project_fund ON allocation_line (project_id, fund_id);

CREATE TRIGGER allocation_entry_no_update BEFORE UPDATE ON allocation_entry
BEGIN SELECT RAISE(ABORT, 'allocations are append-only; post a reversal'); END;
CREATE TRIGGER allocation_entry_no_delete BEFORE DELETE ON allocation_entry
BEGIN SELECT RAISE(ABORT, 'allocations are append-only; post a reversal'); END;
CREATE TRIGGER allocation_line_no_update BEFORE UPDATE ON allocation_line
BEGIN SELECT RAISE(ABORT, 'allocations are append-only; post a reversal'); END;
CREATE TRIGGER allocation_line_no_delete BEFORE DELETE ON allocation_line
BEGIN SELECT RAISE(ABORT, 'allocations are append-only; post a reversal'); END;

-- ---------------------------------------------------------------------------
-- Expenses: one resolution : one DV : one liquidation report
-- ---------------------------------------------------------------------------

-- The semester comes from the project. The stage is not stored: it follows
-- from which milestone is recorded (view expense_status), and the CHECKs
-- below keep the milestones in order.
CREATE TABLE expense (
    id                  INTEGER PRIMARY KEY,
    project_id          INTEGER NOT NULL REFERENCES project(id),
    kind                TEXT    NOT NULL DEFAULT 'standard'
                        CHECK (kind IN ('standard', 'reimbursement', 'supplemental')),
    parent_expense_id   INTEGER REFERENCES expense(id),
    resolution_id       INTEGER REFERENCES resolution(id),   -- one live expense per resolution (index below)
    -- A DV redone after cancellation: the cancelled expense this one replaces.
    replaces_expense_id INTEGER UNIQUE REFERENCES expense(id),
    payee_name          TEXT    NOT NULL,
    payee_position      TEXT,
    purpose             TEXT    NOT NULL,
    activity_starts_on  TEXT    CHECK (activity_starts_on IS NULL OR date(activity_starts_on) IS activity_starts_on),
    activity_ends_on    TEXT    CHECK (activity_ends_on IS NULL OR date(activity_ends_on) IS activity_ends_on),
    dv_document_id      INTEGER UNIQUE REFERENCES document(id),
    dv_signed_on        TEXT    CHECK (dv_signed_on IS NULL OR date(dv_signed_on) IS dv_signed_on),
    withdrawal_slip_no  TEXT,     -- NULL = N/A, paid from cash on hand
    withdrawn_on        TEXT    CHECK (withdrawn_on IS NULL OR date(withdrawn_on) IS withdrawn_on),
    released_on         TEXT    CHECK (released_on IS NULL OR date(released_on) IS released_on),
    receipts_complete_on TEXT   CHECK (receipts_complete_on IS NULL OR date(receipts_complete_on) IS receipts_complete_on),
    lr_document_id      INTEGER UNIQUE REFERENCES document(id),
    lr_adopted_on       TEXT    CHECK (lr_adopted_on IS NULL OR date(lr_adopted_on) IS lr_adopted_on),
    closed_on           TEXT    CHECK (closed_on IS NULL OR date(closed_on) IS closed_on),
    cancelled_on        TEXT    CHECK (cancelled_on IS NULL OR date(cancelled_on) IS cancelled_on),
    created_at          TEXT    NOT NULL,
    CHECK ((kind = 'supplemental') = (parent_expense_id IS NOT NULL)),
    CHECK ((withdrawal_slip_no IS NULL) OR (withdrawn_on IS NOT NULL)),
    -- milestones in order
    CHECK (dv_document_id       IS NULL OR resolution_id  IS NOT NULL),
    CHECK (dv_signed_on         IS NULL OR dv_document_id IS NOT NULL),
    CHECK (withdrawn_on         IS NULL OR dv_signed_on   IS NOT NULL),
    CHECK (released_on          IS NULL OR dv_signed_on   IS NOT NULL),
    CHECK (receipts_complete_on IS NULL OR released_on    IS NOT NULL),
    CHECK (lr_document_id       IS NULL OR released_on    IS NOT NULL),
    CHECK (lr_adopted_on        IS NULL OR lr_document_id IS NOT NULL),
    CHECK (closed_on            IS NULL OR lr_document_id IS NOT NULL),
    -- Cancelling a released expense: see trigger expense_cancel_guard.
    CHECK (cancelled_on         IS NULL OR lr_document_id IS NULL)
) STRICT;

-- One resolution : one live DV : one liquidation report. A cancelled expense
-- frees its resolution for a replacement.
CREATE UNIQUE INDEX expense_one_live_per_resolution ON expense (resolution_id)
    WHERE resolution_id IS NOT NULL AND cancelled_on IS NULL;

-- A replacement redoes a cancelled expense under the same resolution and
-- project.
CREATE TRIGGER expense_replacement_target
BEFORE INSERT ON expense
WHEN NEW.replaces_expense_id IS NOT NULL
 AND NOT EXISTS (SELECT 1 FROM expense o
                  WHERE o.id = NEW.replaces_expense_id AND o.cancelled_on IS NOT NULL
                    AND o.resolution_id IS NEW.resolution_id AND o.project_id = NEW.project_id)
BEGIN
    SELECT RAISE(ABORT, 'a replacement expense redoes a cancelled expense under the same resolution and project');
END;

CREATE TRIGGER expense_keys_fixed
BEFORE UPDATE OF project_id, resolution_id, replaces_expense_id ON expense
WHEN NEW.project_id IS NOT OLD.project_id
  OR NEW.replaces_expense_id IS NOT OLD.replaces_expense_id
  OR (OLD.resolution_id IS NOT NULL AND NEW.resolution_id IS NOT OLD.resolution_id)
BEGIN
    SELECT RAISE(ABORT, 'an expense cannot change project, resolution or the expense it replaces');
END;

CREATE VIEW expense_status AS
SELECT x.id AS expense_id, p.semester_id,
       CASE
           WHEN x.cancelled_on         IS NOT NULL THEN 'cancelled'
           WHEN x.closed_on            IS NOT NULL THEN 'closed'
           WHEN x.lr_document_id       IS NOT NULL THEN 'liquidated'
           WHEN x.receipts_complete_on IS NOT NULL THEN 'receipts_in'
           WHEN x.released_on          IS NOT NULL THEN 'released'
           WHEN x.withdrawn_on         IS NOT NULL THEN 'cash_withdrawn'
           WHEN x.dv_signed_on         IS NOT NULL THEN 'dv_signed'
           WHEN x.dv_document_id       IS NOT NULL THEN 'dv_issued'
           WHEN x.resolution_id        IS NOT NULL THEN 'approved'
           ELSE 'proposed'
       END AS stage
FROM expense x JOIN project p ON p.id = x.project_id;

-- DV lines: budget lines plus at most one contingency line.
CREATE TABLE expense_line (
    id              INTEGER PRIMARY KEY,
    expense_id      INTEGER NOT NULL REFERENCES expense(id),
    line_no         INTEGER NOT NULL CHECK (line_no > 0),
    particulars     TEXT    NOT NULL,
    quantity_milli  INTEGER CHECK (quantity_milli IS NULL OR quantity_milli > 0),
    unit_cost       INTEGER CHECK (unit_cost IS NULL OR unit_cost >= 0),
    amount          INTEGER NOT NULL CHECK (amount >= 0),
    is_contingency  INTEGER NOT NULL DEFAULT 0 CHECK (is_contingency IN (0, 1)),
    UNIQUE (expense_id, line_no)
) STRICT;

CREATE UNIQUE INDEX expense_one_contingency ON expense_line (expense_id) WHERE is_contingency = 1;

-- Per-fund shares as the resolution states them. Must sum to the DV total.
CREATE TABLE expense_fund_share (
    expense_id  INTEGER NOT NULL REFERENCES expense(id),
    fund_id     INTEGER NOT NULL REFERENCES fund(id),
    amount      INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (expense_id, fund_id)
) STRICT, WITHOUT ROWID;

-- Once a DV is issued, its lines and fund shares are what people signed.
-- Correct them by cancelling the expense and redoing it.
CREATE TRIGGER expense_line_locked_insert
BEFORE INSERT ON expense_line
WHEN EXISTS (SELECT 1 FROM expense WHERE id IN (NEW.expense_id) AND dv_document_id IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'the DV is issued; its lines and fund shares are locked');
END;

CREATE TRIGGER expense_line_locked_update
BEFORE UPDATE ON expense_line
WHEN EXISTS (SELECT 1 FROM expense WHERE id IN (OLD.expense_id, NEW.expense_id) AND dv_document_id IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'the DV is issued; its lines and fund shares are locked');
END;

CREATE TRIGGER expense_line_locked_delete
BEFORE DELETE ON expense_line
WHEN EXISTS (SELECT 1 FROM expense WHERE id IN (OLD.expense_id) AND dv_document_id IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'the DV is issued; its lines and fund shares are locked');
END;

CREATE TRIGGER expense_fund_share_locked_insert
BEFORE INSERT ON expense_fund_share
WHEN EXISTS (SELECT 1 FROM expense WHERE id IN (NEW.expense_id) AND dv_document_id IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'the DV is issued; its lines and fund shares are locked');
END;

CREATE TRIGGER expense_fund_share_locked_update
BEFORE UPDATE ON expense_fund_share
WHEN EXISTS (SELECT 1 FROM expense WHERE id IN (OLD.expense_id, NEW.expense_id) AND dv_document_id IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'the DV is issued; its lines and fund shares are locked');
END;

CREATE TRIGGER expense_fund_share_locked_delete
BEFORE DELETE ON expense_fund_share
WHEN EXISTS (SELECT 1 FROM expense WHERE id IN (OLD.expense_id) AND dv_document_id IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'the DV is issued; its lines and fund shares are locked');
END;

-- ---------------------------------------------------------------------------
-- The journal
-- ---------------------------------------------------------------------------
--
-- Each line carries a fund, a location, or both:
--   income            (fund, location, +)         one line per fund
--   disbursement      (fund, location, -)         one line per fund share
--   deposit/withdraw  (NULL, location, -/+)       fund balances unchanged
--   fund transfer     (fund, NULL, -/+)           location balances unchanged
-- Every entry satisfies  sum(amount where fund_id is set)
--                      = sum(amount where location_id is set),
-- so the total of all funds always equals the total of all locations.

CREATE TABLE journal_entry (
    id                 INTEGER PRIMARY KEY,
    semester_id        INTEGER NOT NULL REFERENCES semester(id),
    kind               TEXT    NOT NULL CHECK (kind IN (
                           'opening_balance', 'income', 'disbursement', 'cash_return',
                           'location_transfer', 'fund_transfer', 'bank_adjustment',
                           'petty_cash_spend', 'semester_close', 'turnover', 'reversal')),
    entry_date         TEXT    NOT NULL CHECK (date(entry_date) IS entry_date),
    memo               TEXT,
    reference          TEXT,      -- deposit slip, withdrawal slip, passbook line, AR no.
    resolution_id      INTEGER REFERENCES resolution(id),
    expense_id         INTEGER REFERENCES expense(id),
    document_id        INTEGER REFERENCES document(id),
    -- Storno: a reversal names the entry it undoes (at most once), why, and
    -- who recorded it. Its lines and payments are generated by the database
    -- as the exact mirror of the original (trigger journal_entry_reversal_mirror).
    reverses_entry_id  INTEGER UNIQUE REFERENCES journal_entry(id),
    reason             TEXT,
    recorded_by        TEXT,
    -- A correction: the entry posted in place of a reversed one.
    replaces_entry_id  INTEGER UNIQUE REFERENCES journal_entry(id),
    created_at         TEXT    NOT NULL,
    CHECK ((kind = 'reversal') = (reverses_entry_id IS NOT NULL)),
    CHECK (kind <> 'reversal' OR (COALESCE(length(trim(reason)), 0) > 0
                                  AND COALESCE(length(trim(recorded_by)), 0) > 0)),
    CHECK (kind <> 'reversal' OR replaces_entry_id IS NULL),
    CHECK (kind <> 'fund_transfer' OR resolution_id IS NOT NULL),
    CHECK (kind NOT IN ('disbursement', 'cash_return') OR expense_id IS NOT NULL)
) STRICT;

CREATE INDEX journal_entry_semester ON journal_entry (semester_id, entry_date);
CREATE INDEX journal_entry_expense ON journal_entry (expense_id) WHERE expense_id IS NOT NULL;

CREATE TABLE journal_line (
    id           INTEGER PRIMARY KEY,
    entry_id     INTEGER NOT NULL REFERENCES journal_entry(id),
    fund_id      INTEGER REFERENCES fund(id),
    location_id  INTEGER REFERENCES location(id),
    amount       INTEGER NOT NULL CHECK (amount <> 0),
    CHECK (fund_id IS NOT NULL OR location_id IS NOT NULL)
) STRICT;

CREATE INDEX journal_line_entry ON journal_line (entry_id);
CREATE INDEX journal_line_fund ON journal_line (fund_id) WHERE fund_id IS NOT NULL;
CREATE INDEX journal_line_location ON journal_line (location_id) WHERE location_id IS NOT NULL;

CREATE TRIGGER journal_entry_semester_open
BEFORE INSERT ON journal_entry
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) IS NOT 'open'
BEGIN
    SELECT RAISE(ABORT, 'journal entries can only be posted to an open semester');
END;

CREATE TRIGGER journal_line_semester_open
BEFORE INSERT ON journal_line
WHEN (SELECT s.status FROM journal_entry e JOIN semester s ON s.id = e.semester_id
      WHERE e.id = NEW.entry_id) IS NOT 'open'
BEGIN
    SELECT RAISE(ABORT, 'journal lines can only be posted to an open semester');
END;

-- Lines may only be added to the newest entry, i.e. inside the transaction
-- that created it. An old entry can never gain lines.
CREATE TRIGGER journal_line_newest_entry_only
BEFORE INSERT ON journal_line
WHEN NEW.entry_id IS NOT (SELECT MAX(id) FROM journal_entry)
BEGIN
    SELECT RAISE(ABORT, 'lines can only be added to the entry being posted');
END;

-- A fund line belongs to the entry's semester; only semester close and
-- turnover reach into the next semester's funds.
CREATE TRIGGER journal_line_fund_semester
BEFORE INSERT ON journal_line
WHEN NEW.fund_id IS NOT NULL
 AND (SELECT semester_id FROM fund WHERE id = NEW.fund_id)
     IS NOT (SELECT semester_id FROM journal_entry WHERE id = NEW.entry_id)
 AND (SELECT kind FROM journal_entry WHERE id = NEW.entry_id) NOT IN ('semester_close', 'turnover')
BEGIN
    SELECT RAISE(ABORT, 'fund belongs to another semester');
END;

-- Money leaving a restricted fund needs a resolution that authorizes that
-- fund. Rolling balances forward and reversals are exempt.
CREATE TRIGGER journal_line_restricted_fund
BEFORE INSERT ON journal_line
WHEN NEW.amount < 0
 AND (SELECT restricted FROM fund WHERE id = NEW.fund_id) = 1
 AND (SELECT kind FROM journal_entry WHERE id = NEW.entry_id) NOT IN ('semester_close', 'turnover', 'reversal')
 AND NOT EXISTS (SELECT 1 FROM resolution_authorized_fund a
                   JOIN journal_entry e ON e.resolution_id = a.resolution_id
                  WHERE e.id = NEW.entry_id AND a.fund_id = NEW.fund_id)
BEGIN
    SELECT RAISE(ABORT, 'restricted fund: a resolution authorizing its use is required');
END;

-- Where a reversal posted in a later semester sends fund money: the fund that
-- received the original semester's leftovers. Funds from the Previous
-- Semester, or Funds from the Previous Administration if a turnover happened
-- in between. NULL if that fund does not exist.
CREATE VIEW carry_fund AS
SELECT o.id AS from_semester_id, n.id AS to_semester_id,
       (SELECT c.id FROM fund c
         WHERE c.semester_id = n.id
           AND c.role = CASE WHEN EXISTS (
                   SELECT 1 FROM journal_entry t JOIN semester ts ON ts.id = t.semester_id
                    WHERE t.kind = 'turnover' AND ts.starts_on >= o.starts_on AND ts.starts_on < n.starts_on)
               THEN 'previous_administration' ELSE 'previous_semester' END) AS fund_id
FROM semester o JOIN semester n ON o.starts_on < n.starts_on;

-- A reversal undoes an ordinary entry, in its own semester or a later one,
-- and only when the money has somewhere to go back from.
CREATE TRIGGER journal_entry_reversal_target
BEFORE INSERT ON journal_entry
WHEN NEW.kind = 'reversal'
BEGIN
    SELECT RAISE(ABORT, 'the entry to reverse does not exist')
     WHERE NOT EXISTS (SELECT 1 FROM journal_entry WHERE id = NEW.reverses_entry_id);
    SELECT RAISE(ABORT, 'a reversal cannot itself be reversed; post the entry again')
     WHERE (SELECT kind FROM journal_entry WHERE id = NEW.reverses_entry_id) = 'reversal';
    SELECT RAISE(ABORT, 'a reversal cannot be posted in a semester before the original')
     WHERE (SELECT s.starts_on FROM journal_entry o JOIN semester s ON s.id = o.semester_id
             WHERE o.id = NEW.reverses_entry_id)
         > (SELECT starts_on FROM semester WHERE id = NEW.semester_id);
    SELECT RAISE(ABORT, 'no carried-forward fund in this semester to reverse an earlier semester''s entry against')
     WHERE EXISTS (SELECT 1 FROM journal_line l JOIN fund f ON f.id = l.fund_id
                    WHERE l.entry_id = NEW.reverses_entry_id AND f.semester_id <> NEW.semester_id
                      AND (SELECT fund_id FROM carry_fund
                            WHERE from_semester_id = f.semester_id AND to_semester_id = NEW.semester_id) IS NULL);
END;

-- A replacement corrects a reversed entry of the same kind.
-- A reversal carries its original's expense and resolution (or none), so
-- per-expense sums such as net released include it.
CREATE TRIGGER journal_entry_reversal_links
BEFORE INSERT ON journal_entry
WHEN NEW.kind = 'reversal'
 AND (NEW.expense_id IS NOT (SELECT expense_id FROM journal_entry WHERE id = NEW.reverses_entry_id)
   OR NEW.resolution_id IS NOT (SELECT resolution_id FROM journal_entry WHERE id = NEW.reverses_entry_id))
BEGIN
    SELECT RAISE(ABORT, 'a reversal carries the expense and resolution of the entry it reverses');
END;

CREATE TRIGGER journal_entry_replacement_target
BEFORE INSERT ON journal_entry
WHEN NEW.replaces_entry_id IS NOT NULL
 AND (NOT EXISTS (SELECT 1 FROM journal_entry WHERE reverses_entry_id = NEW.replaces_entry_id)
      OR NEW.kind IS NOT (SELECT kind FROM journal_entry WHERE id = NEW.replaces_entry_id))
BEGIN
    SELECT RAISE(ABORT, 'only a reversed entry can be replaced, by an entry of the same kind');
END;

CREATE TRIGGER journal_entry_no_update BEFORE UPDATE ON journal_entry
BEGIN SELECT RAISE(ABORT, 'the journal is append-only; post a reversal'); END;
CREATE TRIGGER journal_entry_no_delete BEFORE DELETE ON journal_entry
BEGIN SELECT RAISE(ABORT, 'the journal is append-only; post a reversal'); END;
CREATE TRIGGER journal_line_no_update BEFORE UPDATE ON journal_line
BEGIN SELECT RAISE(ABORT, 'the journal is append-only; post a reversal'); END;
CREATE TRIGGER journal_line_no_delete BEFORE DELETE ON journal_line
BEGIN SELECT RAISE(ABORT, 'the journal is append-only; post a reversal'); END;

-- An expense is cancelled only once every peso released for it has come back
-- (its releases reversed), and only with its DV voided. The milestone dates
-- stay: they record what happened. A cancelled expense is final.
CREATE TRIGGER expense_cancel_guard
BEFORE UPDATE OF cancelled_on ON expense
WHEN NEW.cancelled_on IS NOT NULL
 AND (COALESCE((SELECT SUM(l.amount) FROM journal_line l JOIN journal_entry e ON e.id = l.entry_id
                 WHERE e.expense_id = NEW.id AND l.fund_id IS NOT NULL), 0) <> 0
      OR (NEW.dv_document_id IS NOT NULL
          AND (SELECT status FROM document WHERE id = NEW.dv_document_id) IS NOT 'void'))
BEGIN
    SELECT RAISE(ABORT, 'cancel an expense only after its release is reversed and its DV voided');
END;

CREATE TRIGGER expense_cancelled_is_final
BEFORE UPDATE ON expense
WHEN OLD.cancelled_on IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'a cancelled expense cannot be changed; redo it with a replacement');
END;

-- ---------------------------------------------------------------------------
-- Petty cash vouchers and expense receipts
-- ---------------------------------------------------------------------------

CREATE TABLE petty_cash_voucher (
    id            INTEGER PRIMARY KEY,
    project_id    INTEGER NOT NULL REFERENCES project(id),   -- the petty cash project; gives the semester
    fund_id       INTEGER NOT NULL REFERENCES fund(id),
    voucher_date  TEXT    NOT NULL CHECK (date(voucher_date) IS voucher_date),
    purpose       TEXT    NOT NULL,
    payee_name    TEXT    NOT NULL,
    document_id   INTEGER UNIQUE REFERENCES document(id),
    entry_id      INTEGER UNIQUE REFERENCES journal_entry(id),
    created_at    TEXT    NOT NULL
) STRICT;

-- Receipts the proponent hands in. They feed the liquidation report; the
-- journal records only the release and any cash return.
CREATE TABLE expense_receipt (
    id                     INTEGER PRIMARY KEY,
    expense_id             INTEGER REFERENCES expense(id),
    petty_cash_voucher_id  INTEGER REFERENCES petty_cash_voucher(id),
    receipt_date           TEXT    NOT NULL CHECK (date(receipt_date) IS receipt_date),
    reference              TEXT,   -- OR / invoice no.; NULL for no-receipt certifications
    particulars            TEXT    NOT NULL,
    quantity_milli         INTEGER CHECK (quantity_milli IS NULL OR quantity_milli > 0),
    unit_cost              INTEGER CHECK (unit_cost IS NULL OR unit_cost >= 0),
    amount                 INTEGER NOT NULL CHECK (amount > 0),
    attachment_id          INTEGER REFERENCES attachment(id),
    created_at             TEXT    NOT NULL,
    CHECK ((expense_id IS NULL) <> (petty_cash_voucher_id IS NULL))
) STRICT;

CREATE INDEX expense_receipt_expense ON expense_receipt (expense_id) WHERE expense_id IS NOT NULL;

-- Once the liquidation report is issued, its receipts are frozen.
CREATE TRIGGER expense_receipt_locked_insert
BEFORE INSERT ON expense_receipt
WHEN (SELECT lr_document_id FROM expense WHERE id = NEW.expense_id) IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'the liquidation report is issued; receipts are locked');
END;

CREATE TRIGGER expense_receipt_locked_update
BEFORE UPDATE ON expense_receipt
WHEN (SELECT lr_document_id FROM expense WHERE id = OLD.expense_id) IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'the liquidation report is issued; receipts are locked');
END;

CREATE TRIGGER expense_receipt_locked_delete
BEFORE DELETE ON expense_receipt
WHEN (SELECT lr_document_id FROM expense WHERE id = OLD.expense_id) IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'the liquidation report is issued; receipts are locked');
END;

-- ---------------------------------------------------------------------------
-- Audit log (written by Rust for every command)
-- ---------------------------------------------------------------------------

CREATE TABLE audit_log (
    id           INTEGER PRIMARY KEY,
    at           TEXT    NOT NULL,
    action       TEXT    NOT NULL,
    entity       TEXT    NOT NULL,
    entity_id    INTEGER,
    before_json  TEXT    CHECK (before_json IS NULL OR json_valid(before_json)),
    after_json   TEXT    CHECK (after_json IS NULL OR json_valid(after_json))
) STRICT;

CREATE TRIGGER audit_log_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'the audit log is append-only'); END;
CREATE TRIGGER audit_log_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'the audit log is append-only'); END;

-- ---------------------------------------------------------------------------
-- Balance views
-- ---------------------------------------------------------------------------

CREATE VIEW fund_balance AS
SELECT f.id AS fund_id, f.semester_id, f.code, f.name,
       COALESCE(SUM(l.amount), 0) AS balance
FROM fund f
LEFT JOIN journal_line l ON l.fund_id = f.id
GROUP BY f.id;

CREATE VIEW location_balance AS
SELECT loc.id AS location_id, loc.kind, loc.name,
       COALESCE(SUM(l.amount), 0) AS balance
FROM location loc
LEFT JOIN journal_line l ON l.location_id = loc.id
GROUP BY loc.id;

-- The project an entry spends for, derived: through its expense, through the
-- petty cash voucher that points at it, or, for a reversal, through the
-- entry it reverses.
CREATE VIEW journal_entry_project AS
SELECT e.id AS entry_id,
       COALESCE(x.project_id, v.project_id, ox.project_id, ov.project_id) AS project_id
FROM journal_entry e
LEFT JOIN expense x             ON x.id = e.expense_id
LEFT JOIN petty_cash_voucher v  ON v.entry_id = e.id
LEFT JOIN journal_entry o       ON o.id = e.reverses_entry_id
LEFT JOIN expense ox            ON ox.id = o.expense_id
LEFT JOIN petty_cash_voucher ov ON ov.entry_id = o.id;

-- Net spent per project and fund: releases minus cash returns (and petty cash
-- spends), including reversals of those entries.
CREATE VIEW project_fund_spent AS
SELECT ep.project_id, l.fund_id, -SUM(l.amount) AS spent
FROM journal_line l
JOIN journal_entry_project ep ON ep.entry_id = l.entry_id
WHERE ep.project_id IS NOT NULL AND l.fund_id IS NOT NULL
GROUP BY ep.project_id, l.fund_id;

CREATE VIEW project_fund_allocated AS
SELECT project_id, fund_id, SUM(amount) AS allocated
FROM allocation_line
GROUP BY project_id, fund_id;

-- Remaining allocation per project and fund. Negative = overspent (warning).
CREATE VIEW project_fund_remaining AS
SELECT k.project_id, k.fund_id,
       COALESCE(a.allocated, 0) AS allocated,
       COALESCE(s.spent, 0)     AS spent,
       COALESCE(a.allocated, 0) - COALESCE(s.spent, 0) AS remaining
FROM (SELECT project_id, fund_id FROM project_fund_allocated
      UNION SELECT project_id, fund_id FROM project_fund_spent) k
LEFT JOIN project_fund_allocated a ON a.project_id = k.project_id AND a.fund_id = k.fund_id
LEFT JOIN project_fund_spent     s ON s.project_id = k.project_id AND s.fund_id = k.fund_id;

-- Cash, still-allocated and unallocated per fund. Unallocated below zero means
-- the body allocated more than the fund holds: a warning, not a block.
CREATE VIEW fund_allocation AS
SELECT fb.fund_id, fb.semester_id, fb.code, fb.name,
       fb.balance AS cash,
       COALESCE(r.remaining, 0) AS allocated_remaining,
       fb.balance - COALESCE(r.remaining, 0) AS unallocated
FROM fund_balance fb
LEFT JOIN (SELECT fund_id, SUM(remaining) AS remaining
           FROM project_fund_remaining GROUP BY fund_id) r ON r.fund_id = fb.fund_id;

-- Audit view of the journal: every entry with its storno links. Balance views
-- sum all lines, so an original and its reversal net to zero there. Reports
-- that list transactions read this view: hidden_pair marks an original and
-- its reversal posted in the same semester, which a report may leave out
-- together. A reversal posted in a later semester is never hidden: it is a
-- prior-period correction in the semester it was posted in, and the closed
-- semester's report stays as it was.
CREATE VIEW journal_entry_audit AS
SELECT e.id AS entry_id, e.semester_id, e.kind, e.entry_date, e.created_at,
       e.recorded_by, e.reason,
       e.reverses_entry_id,
       r.id  AS reversed_by_entry_id,
       e.replaces_entry_id,
       rp.id AS replaced_by_entry_id,
       CASE WHEN e.kind = 'reversal' THEN 'reversal'
            WHEN r.id IS NOT NULL    THEN 'reversed'
            WHEN e.replaces_entry_id IS NOT NULL THEN 'replacement'
            ELSE 'active' END AS status,
       CASE WHEN e.kind = 'reversal' THEN o.semester_id = e.semester_id
            WHEN r.id IS NOT NULL    THEN r.semester_id = e.semester_id
            ELSE 0 END AS hidden_pair
FROM journal_entry e
LEFT JOIN journal_entry r  ON r.reverses_entry_id = e.id
LEFT JOIN journal_entry o  ON o.id = e.reverses_entry_id
LEFT JOIN journal_entry rp ON rp.replaces_entry_id = e.id;
