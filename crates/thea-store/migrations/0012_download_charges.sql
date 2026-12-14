-- Downloads charged against allowances (M5 step 5.3, accounts.md §5).
--
-- One row per download attempt: `bytes` grows as the caller confirms
-- chunks, and `whole` is set when the last byte is confirmed (that is
-- when a file counts). The table from 0011 had no rows yet.
DROP TABLE file_downloads;
CREATE TABLE file_downloads (
    id      INTEGER PRIMARY KEY,
    file_id INTEGER REFERENCES files (id) ON DELETE SET NULL,
    user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    at      INTEGER NOT NULL,
    bytes   INTEGER NOT NULL DEFAULT 0,
    whole   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX file_downloads_by_user ON file_downloads (user_id, at);
