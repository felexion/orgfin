-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 14: receipts with several items, the budget line
-- each item was spent on, what the payee paid with their own money, and
-- expenses with more than one proponent.

-- Who else proposed the activity, one name per line. The payee is the one who
-- receives the cash and signs.
ALTER TABLE expense ADD COLUMN other_proponents TEXT;

-- A row is one item. The items of one paper have the same `slip`, a number
-- within their expense. NULL is a paper with that one item.
ALTER TABLE expense_receipt ADD COLUMN slip INTEGER CHECK (slip IS NULL OR slip > 0);

-- The line of the DV that the item was spent on. NULL is not in the budget.
ALTER TABLE expense_receipt ADD COLUMN expense_line_id INTEGER REFERENCES expense_line(id);

-- Paid with someone's own money, and paid back from the released cash.
ALTER TABLE expense_receipt ADD COLUMN own_money INTEGER NOT NULL DEFAULT 0 CHECK (own_money IN (0, 1));

CREATE INDEX expense_receipt_line ON expense_receipt (expense_line_id)
    WHERE expense_line_id IS NOT NULL;

CREATE TRIGGER expense_receipt_slip_insert BEFORE INSERT ON expense_receipt
WHEN EXISTS (SELECT 1 FROM expense_receipt o
              WHERE o.expense_id = NEW.expense_id AND o.slip = NEW.slip
                AND (o.receipt_date IS NOT NEW.receipt_date OR o.reference IS NOT NEW.reference
                     OR o.own_money IS NOT NEW.own_money))
BEGIN SELECT RAISE(ABORT, 'the items of one receipt have the same date and number'); END;
CREATE TRIGGER expense_receipt_slip_update
BEFORE UPDATE OF expense_id, slip, receipt_date, reference, own_money ON expense_receipt
WHEN EXISTS (SELECT 1 FROM expense_receipt o
              WHERE o.id <> NEW.id AND o.expense_id = NEW.expense_id AND o.slip = NEW.slip
                AND (o.receipt_date IS NOT NEW.receipt_date OR o.reference IS NOT NEW.reference
                     OR o.own_money IS NOT NEW.own_money))
BEGIN SELECT RAISE(ABORT, 'the items of one receipt have the same date and number'); END;

CREATE TRIGGER expense_receipt_line_insert BEFORE INSERT ON expense_receipt
WHEN NEW.expense_line_id IS NOT NULL
 AND (SELECT expense_id FROM expense_line WHERE id = NEW.expense_line_id) IS NOT NEW.expense_id
BEGIN SELECT RAISE(ABORT, 'a receipt is spent on a budget line of its own expense'); END;
CREATE TRIGGER expense_receipt_line_update
BEFORE UPDATE OF expense_id, expense_line_id ON expense_receipt
WHEN NEW.expense_line_id IS NOT NULL
 AND (SELECT expense_id FROM expense_line WHERE id = NEW.expense_line_id) IS NOT NEW.expense_id
BEGIN SELECT RAISE(ABORT, 'a receipt is spent on a budget line of its own expense'); END;
