-- Music in the file libraries (D-103, #123).

-- A file that is music. The `media` column's check allows only pictures
-- and videos, and `files` can't be rebuilt here (other tables point at it),
-- so music has a column of its own.
ALTER TABLE files ADD COLUMN music INTEGER NOT NULL DEFAULT 0;

-- Listening has its own allowance, `music_bytes`, apart from video's
-- `stream_bytes`, and its own kind of charge.
CREATE TABLE template_allowances_new (
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    resource    TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'music_bytes', 'view_files', 'ratio_bytes', 'ratio_files', 'ratio_free_bytes', 'ratio_free_files')),
    period      TEXT NOT NULL CHECK (period IN ('visit', 'day', 'week', 'month', 'ever')),
    amount      INTEGER,
    PRIMARY KEY (template_id, resource, period),
    CHECK (resource NOT LIKE 'ratio%' OR period = 'ever')
) STRICT;
INSERT INTO template_allowances_new (template_id, resource, period, amount)
    SELECT template_id, resource, period, amount FROM template_allowances;
DROP TABLE template_allowances;
ALTER TABLE template_allowances_new RENAME TO template_allowances;

CREATE TABLE user_allowances_new (
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    resource TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'music_bytes', 'view_files', 'ratio_bytes', 'ratio_files', 'ratio_free_bytes', 'ratio_free_files')),
    period   TEXT NOT NULL CHECK (period IN ('visit', 'day', 'week', 'month', 'ever')),
    amount   INTEGER,
    PRIMARY KEY (user_id, resource, period),
    CHECK (resource NOT LIKE 'ratio%' OR period = 'ever')
) STRICT;
INSERT INTO user_allowances_new (user_id, resource, period, amount)
    SELECT user_id, resource, period, amount FROM user_allowances;
DROP TABLE user_allowances;
ALTER TABLE user_allowances_new RENAME TO user_allowances;

CREATE TABLE media_charges_new (
    id      INTEGER PRIMARY KEY,
    user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    file_id INTEGER REFERENCES files (id) ON DELETE SET NULL,
    at      INTEGER NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('view', 'stream', 'music')),
    amount  INTEGER NOT NULL
);
INSERT INTO media_charges_new (id, user_id, file_id, at, kind, amount)
    SELECT id, user_id, file_id, at, kind, amount FROM media_charges;
DROP TABLE media_charges;
ALTER TABLE media_charges_new RENAME TO media_charges;
CREATE INDEX media_charges_by_user ON media_charges (user_id, kind, at);
