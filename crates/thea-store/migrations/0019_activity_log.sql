-- The activity log the sysop reads (data-model.md §3.11, M6 step 6.1).
--
-- One row per event: who (none for a bad login or the board itself), on
-- which node, what kind, the row it is about (a file, a topic, a letter)
-- and a line of text. Never the words of mail or chat.
CREATE TABLE activity_log (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    node INTEGER,
    kind TEXT NOT NULL,
    related_id INTEGER,
    text TEXT NOT NULL DEFAULT ''
);
CREATE INDEX activity_log_at ON activity_log (at);
CREATE INDEX activity_log_user ON activity_log (user_id, at);
