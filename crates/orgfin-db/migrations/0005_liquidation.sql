-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- OrgFin schema, migration 5: one number pattern for every document, a number
-- for the member list, and the Cash Return Receipt of an expense.

INSERT INTO doc_type (code, name) VALUES ('ML', 'Member List');

-- Until now only the DV's pattern could be changed. It becomes everyone's when
-- it names the document. One without {doc} would give two kinds of document
-- the same number, so those books move to the standard pattern.
UPDATE doc_type
   SET reset_period = (SELECT reset_period FROM doc_type WHERE code = 'DV'),
       pattern      = (SELECT pattern FROM doc_type WHERE code = 'DV')
 WHERE (SELECT pattern FROM doc_type WHERE code = 'DV') LIKE '%{doc}%';
UPDATE doc_type
   SET reset_period = 'academic_year',
       pattern      = 'ORGFIN-{org}-{doc}-AY{ay}-{seq:3}'
 WHERE pattern NOT LIKE '%{doc}%';

-- The receipt for unspent cash that came back. The liquidation report has its
-- own column since migration 1.
ALTER TABLE expense ADD COLUMN crr_document_id INTEGER REFERENCES document(id)
    CHECK (crr_document_id IS NULL OR receipts_complete_on IS NOT NULL);
CREATE UNIQUE INDEX expense_crr_document ON expense (crr_document_id)
    WHERE crr_document_id IS NOT NULL;
