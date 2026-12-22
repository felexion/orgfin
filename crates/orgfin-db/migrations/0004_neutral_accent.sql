-- SPDX-License-Identifier: GPL-3.0-or-later
-- The first 0.2.0-alpha builds gave every organization a green accent nobody
-- had chosen. Books opened with one move to the neutral default of 0003.
UPDATE org SET accent = '#262626' WHERE accent = '#1f8a5b';
