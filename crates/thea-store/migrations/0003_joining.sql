-- Joining for M3 (docs/accounts.md §1, D-17).

-- Set when a board in `approval` mode makes the account; cleared when a
-- sysop approves it.
ALTER TABLE users ADD COLUMN awaiting_approval INTEGER NOT NULL DEFAULT 0;

-- Invitation codes, stored hashed like tokens.
CREATE TABLE invites (
    id         INTEGER PRIMARY KEY,
    hash       BLOB NOT NULL UNIQUE,             -- BLAKE3 of the code, normalised
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER,                          -- NULL: never
    uses_left  INTEGER NOT NULL CHECK (uses_left >= 0)
) STRICT;
