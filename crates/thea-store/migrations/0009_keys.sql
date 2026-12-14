-- Keys for private messages (M4 step 4.7, data-model.md §3.9, e2e.md §7).
--
-- Public keys only: the private keys never leave the caller's terminal
-- unlocked. A member's current keys are the row without `revoked_at`.
CREATE TABLE user_keys (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- The age recipient (text) and the Ed25519 verifying key (32 bytes).
    encryption_key TEXT NOT NULL,
    signing_key BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    revoked_at INTEGER
);
CREATE INDEX user_keys_user ON user_keys (user_id, revoked_at);

-- The locked key backup (D-37): the server cannot open it.
CREATE TABLE key_backups (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    blob BLOB NOT NULL,
    updated_at INTEGER NOT NULL
);
