-- Credits (M6 step 6.3, accounts.md §6, D-14): whole points, changed
-- only by rows here; a member's balance is the sum of their rows.
-- `kind` says where a row came from: 'start' (a template's starting
-- balance), 'grant' (the sysop), 'purchase' (a Purchase on a screen),
-- 'file' (a file's price), 'share' (an uploader's share of it, D-73) or
-- 'addon'. `related` is the file, for 'file' and 'share'.
CREATE TABLE credit_ledger (
    id      INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    at      INTEGER NOT NULL,
    amount  INTEGER NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('start', 'grant', 'purchase', 'file', 'share', 'addon')),
    reason  TEXT NOT NULL,
    related INTEGER
);
CREATE INDEX credit_ledger_by_user ON credit_ledger (user_id, at);
CREATE INDEX credit_ledger_by_related ON credit_ledger (kind, related, user_id);

-- A library's price per file, for files without their own (Q7).
ALTER TABLE libraries ADD COLUMN price INTEGER NOT NULL DEFAULT 0 CHECK (price >= 0);
