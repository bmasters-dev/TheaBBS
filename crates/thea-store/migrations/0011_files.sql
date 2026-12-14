-- File libraries (M5 step 5.1, data-model.md §3.7).
--
-- A library is one folder on disk in a conference. Who may see, download
-- or upload is in `permissions` at library scope (accounts.md §4.1).
CREATE TABLE libraries (
    id            INTEGER PRIMARY KEY,
    conference_id INTEGER NOT NULL REFERENCES conferences (id) ON DELETE CASCADE,
    name          TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    title         TEXT    NOT NULL,
    description   TEXT    NOT NULL DEFAULT '',
    path          TEXT    NOT NULL,
    writable      INTEGER NOT NULL DEFAULT 0,
    sort_order    INTEGER NOT NULL DEFAULT 0
);

-- `status` is 'pending' (waiting for the sysop) or 'approved'. `missing`
-- marks a file whose bytes are no longer in the folder (found by a scan).
-- `description` is a rich-text document in CBOR, or empty. `thumbnail`
-- is the hash of a small picture (asset), `listing` an archive's listing
-- in CBOR (step 5.5).
CREATE TABLE files (
    id             INTEGER PRIMARY KEY,
    library_id     INTEGER NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    name           TEXT    NOT NULL,
    title          TEXT    NOT NULL DEFAULT '',
    description    BLOB    NOT NULL DEFAULT x'',
    size           INTEGER NOT NULL,
    hash           BLOB    NOT NULL,
    file_date      INTEGER NOT NULL,
    uploaded_at    INTEGER NOT NULL,
    uploaded_by    INTEGER REFERENCES users (id) ON DELETE SET NULL,
    status         TEXT    NOT NULL DEFAULT 'approved' CHECK (status IN ('pending', 'approved')),
    price          INTEGER NOT NULL DEFAULT 0,
    download_count INTEGER NOT NULL DEFAULT 0,
    thumbnail      BLOB,
    listing        BLOB,
    missing        INTEGER NOT NULL DEFAULT 0,
    UNIQUE (library_id, name)
);
CREATE INDEX files_by_hash ON files (hash);
CREATE INDEX files_by_date ON files (uploaded_at);

CREATE TABLE file_downloads (
    file_id INTEGER NOT NULL REFERENCES files (id) ON DELETE CASCADE,
    user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    at      INTEGER NOT NULL,
    bytes   INTEGER NOT NULL
);
CREATE INDEX file_downloads_by_user ON file_downloads (user_id, at);

-- "New since your last visit" per library.
CREATE TABLE library_seen (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    library_id INTEGER NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    seen_until INTEGER NOT NULL,
    PRIMARY KEY (user_id, library_id)
);

-- The highest offset confirmed per caller and file, so a resumed
-- download is never charged twice (protocol.md §8).
CREATE TABLE transfer_progress (
    user_id   INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    file_id   INTEGER NOT NULL REFERENCES files (id) ON DELETE CASCADE,
    confirmed INTEGER NOT NULL,
    PRIMARY KEY (user_id, file_id)
);

-- Full-text search over files (content.md §5, §7); kept by the store,
-- with the file's id as rowid. `body` is the description as plain text.
CREATE VIRTUAL TABLE files_fts USING fts5 (name, title, body);
