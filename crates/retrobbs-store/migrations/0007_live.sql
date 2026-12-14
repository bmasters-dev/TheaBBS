-- Live events (M4 step 4.5, data-model.md §3.11).
--
-- `retrobbs-admin broadcast` writes a row; the running server reads new
-- rows every second and shows them to the callers who are on. Rows are
-- kept as a record and never shown twice.
CREATE TABLE broadcasts (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    -- NULL: everyone who is on.
    to_user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);

-- Messages left for the sysop when paging finds nobody (outside paging
-- hours, or no sysop on). They become system mail with M4 step 4.8.
CREATE TABLE sysop_messages (
    id INTEGER PRIMARY KEY,
    from_user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    from_handle TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
