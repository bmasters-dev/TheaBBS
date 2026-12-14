-- Forums (M4 step 4.4, data-model.md §3.7 and §3.8).
--
-- A conference has a short name that screens use (`OpenForums(conference:
-- "main")`) and a title callers see. Message bodies are rich-text
-- documents in their CBOR form (content.md §1).
CREATE TABLE conferences (
    id          INTEGER PRIMARY KEY,
    name        TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    title       TEXT    NOT NULL,
    description TEXT    NOT NULL DEFAULT '',
    sort_order  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE topics (
    id            INTEGER PRIMARY KEY,
    conference_id INTEGER NOT NULL REFERENCES conferences (id) ON DELETE CASCADE,
    title         TEXT    NOT NULL,
    created_by    INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at    INTEGER NOT NULL,
    last_post_at  INTEGER NOT NULL,
    sticky        INTEGER NOT NULL DEFAULT 0,
    locked        INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX topics_by_conference ON topics (conference_id, last_post_at);

CREATE TABLE messages (
    id          INTEGER PRIMARY KEY,
    topic_id    INTEGER NOT NULL REFERENCES topics (id) ON DELETE CASCADE,
    parent_id   INTEGER REFERENCES messages (id) ON DELETE SET NULL,
    author_id   INTEGER REFERENCES users (id) ON DELETE SET NULL,
    to_user_id  INTEGER REFERENCES users (id) ON DELETE SET NULL,
    body        BLOB    NOT NULL,
    created_at  INTEGER NOT NULL,
    edited_at   INTEGER,
    deleted     INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX messages_by_topic ON messages (topic_id, id);
CREATE INDEX messages_to_user ON messages (to_user_id);

CREATE TABLE topic_reads (
    user_id              INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    topic_id             INTEGER NOT NULL REFERENCES topics (id) ON DELETE CASCADE,
    last_read_message_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, topic_id)
);
