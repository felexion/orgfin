-- SPDX-License-Identifier: GPL-3.0-or-later
-- The semester's development plan, and the treasurer's report for a meeting.
-- Budget against actual and audit packets are computed, so they need nothing.

-- ---------------------------------------------------------------------------
-- Development plan
-- ---------------------------------------------------------------------------

-- The funds a planned project charges, before the plan is adopted. Adopting
-- it copies these to a `dev_plan` allocation entry, which is what counts.
CREATE TABLE plan_share (
    project_id  INTEGER NOT NULL REFERENCES project(id),
    fund_id     INTEGER NOT NULL REFERENCES fund(id),
    amount      INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (project_id, fund_id)
) STRICT, WITHOUT ROWID;

-- Computed from the budget lines when the project is saved, never typed.
ALTER TABLE project ADD COLUMN plan_contingency INTEGER NOT NULL DEFAULT 0
    CHECK (plan_contingency >= 0);

-- The printed plan. Making it again voids the earlier paper.
ALTER TABLE dev_plan ADD COLUMN document_id INTEGER REFERENCES document(id);

-- An adopted plan can't change. Its projects' own rows can, because an
-- unrelated record may still touch them, but not what the body adopted.
CREATE TRIGGER plan_share_adopted_insert BEFORE INSERT ON plan_share
WHEN EXISTS (SELECT 1 FROM project p JOIN dev_plan d ON d.semester_id = p.semester_id
              WHERE p.id = NEW.project_id AND d.adopted_on IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'The development plan is adopted. Reopen it to change it.'); END;
CREATE TRIGGER plan_share_adopted_update BEFORE UPDATE ON plan_share
WHEN EXISTS (SELECT 1 FROM project p JOIN dev_plan d ON d.semester_id = p.semester_id
              WHERE p.id = OLD.project_id AND d.adopted_on IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'The development plan is adopted. Reopen it to change it.'); END;
CREATE TRIGGER plan_share_adopted_delete BEFORE DELETE ON plan_share
WHEN EXISTS (SELECT 1 FROM project p JOIN dev_plan d ON d.semester_id = p.semester_id
              WHERE p.id = OLD.project_id AND d.adopted_on IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'The development plan is adopted. Reopen it to change it.'); END;
CREATE TRIGGER plan_line_adopted_insert BEFORE INSERT ON project_budget_line
WHEN EXISTS (SELECT 1 FROM project p JOIN dev_plan d ON d.semester_id = p.semester_id
              WHERE p.id = NEW.project_id AND d.adopted_on IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'The development plan is adopted. Reopen it to change it.'); END;
CREATE TRIGGER plan_line_adopted_update BEFORE UPDATE ON project_budget_line
WHEN EXISTS (SELECT 1 FROM project p JOIN dev_plan d ON d.semester_id = p.semester_id
              WHERE p.id = OLD.project_id AND d.adopted_on IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'The development plan is adopted. Reopen it to change it.'); END;
CREATE TRIGGER plan_line_adopted_delete BEFORE DELETE ON project_budget_line
WHEN EXISTS (SELECT 1 FROM project p JOIN dev_plan d ON d.semester_id = p.semester_id
              WHERE p.id = OLD.project_id AND d.adopted_on IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'The development plan is adopted. Reopen it to change it.'); END;

CREATE TRIGGER dev_plan_closed_insert BEFORE INSERT ON dev_plan
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
-- The printed plan can still be made again.
CREATE TRIGGER dev_plan_closed_update BEFORE UPDATE OF semester_id, adopted_on, notes ON dev_plan
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER plan_share_closed_insert BEFORE INSERT ON plan_share
WHEN (SELECT s.status FROM project p JOIN semester s ON s.id = p.semester_id
       WHERE p.id = NEW.project_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER plan_share_closed_delete BEFORE DELETE ON plan_share
WHEN (SELECT s.status FROM project p JOIN semester s ON s.id = p.semester_id
       WHERE p.id = OLD.project_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER plan_line_closed_insert BEFORE INSERT ON project_budget_line
WHEN (SELECT s.status FROM project p JOIN semester s ON s.id = p.semester_id
       WHERE p.id = NEW.project_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER plan_line_closed_delete BEFORE DELETE ON project_budget_line
WHEN (SELECT s.status FROM project p JOIN semester s ON s.id = p.semester_id
       WHERE p.id = OLD.project_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER committee_closed_insert BEFORE INSERT ON committee
WHEN (SELECT status FROM semester WHERE id = NEW.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER committee_closed_update BEFORE UPDATE ON committee
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;
CREATE TRIGGER committee_closed_delete BEFORE DELETE ON committee
WHEN (SELECT status FROM semester WHERE id = OLD.semester_id) = 'closed'
BEGIN SELECT RAISE(ABORT, 'That semester is closed, so its records can''t change.'); END;

-- ---------------------------------------------------------------------------
-- Report for a meeting
-- ---------------------------------------------------------------------------

INSERT INTO doc_type (code, name, pattern, reset_period)
SELECT 'MR', 'Treasurer''s Report', pattern, reset_period FROM doc_type WHERE code = 'DV';

-- What the report was for, such as "General Assembly". Statements leave it empty.
ALTER TABLE period_statement ADD COLUMN meeting TEXT;
