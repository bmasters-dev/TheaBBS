-- Galleries, viewing and streaming (M5 step 5.5, D-54 to D-57).

-- Two more allowances: bytes streamed and pictures viewed. SQLite cannot
-- change a CHECK, so the two allowance tables are made again.
CREATE TABLE template_allowances_new (
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    resource    TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'view_files')),
    period      TEXT NOT NULL CHECK (period IN ('call', 'day', 'week', 'month', 'ever')),
    amount      INTEGER,
    PRIMARY KEY (template_id, resource, period)
) STRICT;
INSERT INTO template_allowances_new SELECT * FROM template_allowances;
DROP TABLE template_allowances;
ALTER TABLE template_allowances_new RENAME TO template_allowances;

CREATE TABLE user_allowances_new (
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    resource TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'view_files')),
    period   TEXT NOT NULL CHECK (period IN ('call', 'day', 'week', 'month', 'ever')),
    amount   INTEGER,
    PRIMARY KEY (user_id, resource, period)
) STRICT;
INSERT INTO user_allowances_new SELECT * FROM user_allowances;
DROP TABLE user_allowances;
ALTER TABLE user_allowances_new RENAME TO user_allowances;

-- How a library shows at first: a list, or a gallery of thumbnails.
ALTER TABLE libraries ADD COLUMN view TEXT NOT NULL DEFAULT 'details'
    CHECK (view IN ('details', 'thumbnails'));

-- What a file is, for galleries: 'picture', 'video' or NULL (anything
-- else). `preview` is the hash of the large copy pictures are viewed in
-- (made on first view); `duration` a video's length in seconds.
ALTER TABLE files ADD COLUMN media TEXT CHECK (media IN ('picture', 'video'));
ALTER TABLE files ADD COLUMN preview BLOB;
ALTER TABLE files ADD COLUMN duration REAL;

-- Viewing and streaming, charged against their own allowances (D-57):
-- `amount` is 1 per picture viewed, or the bytes streamed.
CREATE TABLE media_charges (
    id      INTEGER PRIMARY KEY,
    user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    file_id INTEGER REFERENCES files (id) ON DELETE SET NULL,
    at      INTEGER NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('view', 'stream')),
    amount  INTEGER NOT NULL
);
CREATE INDEX media_charges_by_user ON media_charges (user_id, kind, at);
