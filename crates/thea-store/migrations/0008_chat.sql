-- Chat rooms (M4 step 4.6, data-model.md §3.13).
--
-- A room has a short name that screens use (`Chat("lobby")`) and a title
-- callers see. `access` is an expression over the caller's facts (NULL:
-- every member). Lines are kept only for rooms with `keep_log` set.
CREATE TABLE chat_rooms (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    title TEXT NOT NULL,
    topic TEXT NOT NULL DEFAULT '',
    access TEXT,
    keep_log INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE chat_lines (
    id INTEGER PRIMARY KEY,
    room_id INTEGER NOT NULL REFERENCES chat_rooms(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    handle TEXT NOT NULL,
    -- 0: said, 1: an action (/me).
    action INTEGER NOT NULL DEFAULT 0,
    text TEXT NOT NULL
);
CREATE INDEX chat_lines_room ON chat_lines (room_id, id);
