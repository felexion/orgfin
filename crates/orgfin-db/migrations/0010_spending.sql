-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 10: reimbursements, spending above the released
-- amount, acknowledgement receipts and petty cash.

-- ---------------------------------------------------------------------------
-- Reimbursements and additional payments
-- ---------------------------------------------------------------------------

-- What the payee signs when they are paid back.
ALTER TABLE expense ADD COLUMN rer_document_id INTEGER REFERENCES document(id)
    CHECK (rer_document_id IS NULL OR released_on IS NOT NULL);
CREATE UNIQUE INDEX expense_rer_document ON expense (rer_document_id)
    WHERE rer_document_id IS NOT NULL;

-- An additional (supplemental) payment has no receipts and no report of its
-- own. Once it is released, it is as far along as the expense it adds to.
DROP VIEW expense_status;
CREATE VIEW expense_status AS
SELECT x.id AS expense_id, p.semester_id,
       CASE
           WHEN x.cancelled_on IS NOT NULL THEN 'cancelled'
           WHEN COALESCE(x.closed_on, m.closed_on) IS NOT NULL THEN 'closed'
           WHEN COALESCE(x.lr_document_id, m.lr_document_id) IS NOT NULL THEN 'liquidated'
           WHEN COALESCE(x.receipts_complete_on, m.receipts_complete_on) IS NOT NULL THEN 'receipts_in'
           WHEN x.released_on    IS NOT NULL THEN 'released'
           WHEN x.withdrawn_on   IS NOT NULL THEN 'cash_withdrawn'
           WHEN x.dv_signed_on   IS NOT NULL THEN 'dv_signed'
           WHEN x.dv_document_id IS NOT NULL THEN 'dv_issued'
           WHEN x.resolution_id  IS NOT NULL THEN 'approved'
           ELSE 'proposed'
       END AS stage
FROM expense x JOIN project p ON p.id = x.project_id
LEFT JOIN expense m ON m.id = x.parent_expense_id AND x.released_on IS NOT NULL;

CREATE TRIGGER expense_supplemental_target
BEFORE INSERT ON expense
WHEN NEW.kind = 'supplemental'
 AND NOT EXISTS (SELECT 1 FROM expense o
                  WHERE o.id = NEW.parent_expense_id AND o.kind = 'standard'
                    AND o.project_id = NEW.project_id AND o.cancelled_on IS NULL
                    AND o.released_on IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'An additional payment belongs to a released expense of the same project.');
END;

CREATE TRIGGER expense_kind_fixed
BEFORE UPDATE OF kind, parent_expense_id ON expense
WHEN NEW.kind IS NOT OLD.kind OR NEW.parent_expense_id IS NOT OLD.parent_expense_id
BEGIN
    SELECT RAISE(ABORT, 'An expense can''t become another kind. Cancel it and make a new one.');
END;

-- One additional payment at a time.
CREATE UNIQUE INDEX expense_one_open_supplement ON expense (parent_expense_id)
    WHERE parent_expense_id IS NOT NULL AND released_on IS NULL AND cancelled_on IS NULL;

CREATE TRIGGER expense_cancel_after_supplements
BEFORE UPDATE OF cancelled_on ON expense
WHEN NEW.cancelled_on IS NOT NULL
 AND EXISTS (SELECT 1 FROM expense s WHERE s.parent_expense_id = NEW.id AND s.cancelled_on IS NULL)
BEGIN
    SELECT RAISE(ABORT, 'Cancel the additional payment for this expense first.');
END;

-- ---------------------------------------------------------------------------
-- Receipts
-- ---------------------------------------------------------------------------

-- An Acknowledgement Receipt, signed by a vendor who can't issue an official
-- one. A copy of an expense keeps the receipts and their papers, so two rows
-- may name the same document.
ALTER TABLE expense_receipt ADD COLUMN vendor_name TEXT;
ALTER TABLE expense_receipt ADD COLUMN ar_document_id INTEGER REFERENCES document(id)
    CHECK (ar_document_id IS NULL OR length(trim(COALESCE(vendor_name, ''))) > 0);
CREATE INDEX expense_receipt_voucher ON expense_receipt (petty_cash_voucher_id)
    WHERE petty_cash_voucher_id IS NOT NULL;

-- Receipts that an issued DV pays: all those of a reimbursement, and those an
-- additional payment was computed from, until it is released or cancelled.
CREATE VIEW expense_receipts_locked AS
SELECT x.id AS expense_id FROM expense x
 WHERE x.kind = 'reimbursement' AND x.dv_document_id IS NOT NULL
UNION
SELECT s.parent_expense_id FROM expense s
 WHERE s.parent_expense_id IS NOT NULL AND s.dv_document_id IS NOT NULL
   AND s.released_on IS NULL AND s.cancelled_on IS NULL;

CREATE TRIGGER expense_receipt_dv_insert BEFORE INSERT ON expense_receipt
WHEN NEW.expense_id IN (SELECT expense_id FROM expense_receipts_locked)
BEGIN SELECT RAISE(ABORT, 'A DV was issued for these receipts, so they can''t change. Cancel that DV first.'); END;
CREATE TRIGGER expense_receipt_dv_update
BEFORE UPDATE OF expense_id, receipt_date, reference, particulars, quantity_milli, unit_cost, amount ON expense_receipt
WHEN OLD.expense_id IN (SELECT expense_id FROM expense_receipts_locked)
BEGIN SELECT RAISE(ABORT, 'A DV was issued for these receipts, so they can''t change. Cancel that DV first.'); END;
CREATE TRIGGER expense_receipt_dv_delete BEFORE DELETE ON expense_receipt
WHEN OLD.expense_id IN (SELECT expense_id FROM expense_receipts_locked)
BEGIN SELECT RAISE(ABORT, 'A DV was issued for these receipts, so they can''t change. Cancel that DV first.'); END;

-- ---------------------------------------------------------------------------
-- Petty cash
-- ---------------------------------------------------------------------------

-- One petty cash budget per semester.
CREATE UNIQUE INDEX project_one_petty_cash ON project (semester_id) WHERE kind = 'petty_cash';

-- At or below this much, OrgFin reminds the treasurer to refill it.
ALTER TABLE org ADD COLUMN petty_cash_low INTEGER CHECK (petty_cash_low IS NULL OR petty_cash_low >= 0);

-- Setting up, refilling or giving back petty cash: the budget, and the cash
-- that moved with it. No cash moves when it was in Petty Cash already.
CREATE TABLE petty_cash_funding (
    allocation_entry_id  INTEGER PRIMARY KEY REFERENCES allocation_entry(id),
    journal_entry_id     INTEGER UNIQUE REFERENCES journal_entry(id)
) STRICT;
CREATE TRIGGER petty_cash_funding_no_update BEFORE UPDATE ON petty_cash_funding
BEGIN SELECT RAISE(ABORT, 'petty cash funding is append-only; undo it instead'); END;
CREATE TRIGGER petty_cash_funding_no_delete BEFORE DELETE ON petty_cash_funding
BEGIN SELECT RAISE(ABORT, 'petty cash funding is append-only; undo it instead'); END;

CREATE TRIGGER petty_cash_voucher_project BEFORE INSERT ON petty_cash_voucher
WHEN (SELECT kind FROM project WHERE id = NEW.project_id) IS NOT 'petty_cash'
  OR (SELECT semester_id FROM project WHERE id = NEW.project_id)
     IS NOT (SELECT semester_id FROM fund WHERE id = NEW.fund_id)
BEGIN SELECT RAISE(ABORT, 'a petty cash voucher spends the petty cash of its own semester'); END;
CREATE TRIGGER petty_cash_voucher_closed_insert BEFORE INSERT ON petty_cash_voucher
WHEN (SELECT s.status FROM project p JOIN semester s ON s.id = p.semester_id
       WHERE p.id = NEW.project_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

-- Once its money is out, a voucher is what people signed. Void it instead.
CREATE TRIGGER petty_cash_voucher_final_update BEFORE UPDATE ON petty_cash_voucher
WHEN OLD.entry_id IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'A petty cash voucher can''t change. Void it and make a new one.'); END;
CREATE TRIGGER petty_cash_voucher_final_delete BEFORE DELETE ON petty_cash_voucher
WHEN OLD.entry_id IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'A petty cash voucher can''t change. Void it and make a new one.'); END;
CREATE TRIGGER petty_cash_line_final_insert BEFORE INSERT ON expense_receipt
WHEN (SELECT entry_id FROM petty_cash_voucher WHERE id = NEW.petty_cash_voucher_id) IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'A petty cash voucher can''t change. Void it and make a new one.'); END;
CREATE TRIGGER petty_cash_line_final_update
BEFORE UPDATE OF petty_cash_voucher_id, receipt_date, reference, particulars, quantity_milli, unit_cost, amount ON expense_receipt
WHEN (SELECT entry_id FROM petty_cash_voucher WHERE id = OLD.petty_cash_voucher_id) IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'A petty cash voucher can''t change. Void it and make a new one.'); END;
CREATE TRIGGER petty_cash_line_final_delete BEFORE DELETE ON expense_receipt
WHEN (SELECT entry_id FROM petty_cash_voucher WHERE id = OLD.petty_cash_voucher_id) IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'A petty cash voucher can''t change. Void it and make a new one.'); END;

-- ---------------------------------------------------------------------------
-- Files can also belong to a petty cash voucher. The rule that a file has one
-- owner is part of the table, so the table is made again with its rows.
-- ---------------------------------------------------------------------------

CREATE TABLE record_file_new (
    id                     INTEGER PRIMARY KEY,
    attachment_id          INTEGER NOT NULL REFERENCES attachment(id),
    resolution_id          INTEGER REFERENCES resolution(id),
    expense_id             INTEGER REFERENCES expense(id),
    petty_cash_voucher_id  INTEGER REFERENCES petty_cash_voucher(id),
    file_name              TEXT    NOT NULL CHECK (length(trim(file_name)) > 0),
    added_at               TEXT    NOT NULL,
    removed_at             TEXT,
    CHECK ((resolution_id IS NOT NULL) + (expense_id IS NOT NULL) + (petty_cash_voucher_id IS NOT NULL) = 1)
) STRICT;
INSERT INTO record_file_new (id, attachment_id, resolution_id, expense_id, file_name, added_at, removed_at)
SELECT id, attachment_id, resolution_id, expense_id, file_name, added_at, removed_at FROM record_file;
DROP TABLE record_file;
ALTER TABLE record_file_new RENAME TO record_file;

CREATE UNIQUE INDEX record_file_resolution ON record_file (resolution_id, attachment_id)
    WHERE resolution_id IS NOT NULL AND removed_at IS NULL;
CREATE UNIQUE INDEX record_file_expense ON record_file (expense_id, attachment_id)
    WHERE expense_id IS NOT NULL AND removed_at IS NULL;
CREATE UNIQUE INDEX record_file_voucher ON record_file (petty_cash_voucher_id, attachment_id)
    WHERE petty_cash_voucher_id IS NOT NULL AND removed_at IS NULL;

CREATE TRIGGER record_file_only_removed
BEFORE UPDATE ON record_file
WHEN OLD.removed_at IS NOT NULL OR NEW.removed_at IS NULL
  OR NEW.attachment_id IS NOT OLD.attachment_id OR NEW.resolution_id IS NOT OLD.resolution_id
  OR NEW.expense_id IS NOT OLD.expense_id OR NEW.petty_cash_voucher_id IS NOT OLD.petty_cash_voucher_id
  OR NEW.file_name IS NOT OLD.file_name OR NEW.added_at IS NOT OLD.added_at
BEGIN
    SELECT RAISE(ABORT, 'an attached file can only be removed');
END;
CREATE TRIGGER record_file_no_delete
BEFORE DELETE ON record_file
BEGIN
    SELECT RAISE(ABORT, 'an attached file can only be removed');
END;

