-- Download ratios (D-72), kept as allowances for the period 'ever'.
-- SQLite cannot change a CHECK, so the two allowance tables are made
-- again, as in 0013. A ratio is allowed only for 'ever'.
CREATE TABLE template_allowances_new (
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    resource    TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'view_files', 'ratio_bytes', 'ratio_files', 'ratio_free_bytes', 'ratio_free_files')),
    period      TEXT NOT NULL CHECK (period IN ('call', 'day', 'week', 'month', 'ever')),
    amount      INTEGER,
    PRIMARY KEY (template_id, resource, period),
    CHECK (resource NOT LIKE 'ratio%' OR period = 'ever')
) STRICT;
INSERT INTO template_allowances_new SELECT * FROM template_allowances;
DROP TABLE template_allowances;
ALTER TABLE template_allowances_new RENAME TO template_allowances;

CREATE TABLE user_allowances_new (
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    resource TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'view_files', 'ratio_bytes', 'ratio_files', 'ratio_free_bytes', 'ratio_free_files')),
    period   TEXT NOT NULL CHECK (period IN ('call', 'day', 'week', 'month', 'ever')),
    amount   INTEGER,
    PRIMARY KEY (user_id, resource, period),
    CHECK (resource NOT LIKE 'ratio%' OR period = 'ever')
) STRICT;
INSERT INTO user_allowances_new SELECT * FROM user_allowances;
DROP TABLE user_allowances;
ALTER TABLE user_allowances_new RENAME TO user_allowances;
