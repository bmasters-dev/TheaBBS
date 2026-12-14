-- Flags, templates and allowances for M3 (docs/data-model.md §3.2 to §3.4,
-- docs/accounts.md §3). Allowances are stored now so templates are
-- complete; nothing enforces them until M6.

-- The sysop's list of flags. A flag need not be defined to be held.
-- `screen_settable`: screens may set, clear and toggle it (SetFlag, ...);
-- any other flag only the sysop, templates and add-ons can change.
CREATE TABLE flag_definitions (
    name            TEXT PRIMARY KEY,                -- lower case
    description     TEXT NOT NULL DEFAULT '',
    granted_to_all  INTEGER NOT NULL DEFAULT 0,
    screen_settable INTEGER NOT NULL DEFAULT 0
) STRICT;

ALTER TABLE templates ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE templates ADD COLUMN start_balance INTEGER NOT NULL DEFAULT 0;
-- Screens may apply it with ApplyTemplate.
ALTER TABLE templates ADD COLUMN screen_applicable INTEGER NOT NULL DEFAULT 0;

CREATE TABLE template_flags (
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    flag        TEXT NOT NULL,                       -- lower case
    PRIMARY KEY (template_id, flag)
) STRICT;

-- NULL amount = unlimited.
CREATE TABLE template_allowances (
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    resource    TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files')),
    period      TEXT NOT NULL CHECK (period IN ('call', 'day', 'week', 'month', 'ever')),
    amount      INTEGER,
    PRIMARY KEY (template_id, resource, period)
) STRICT;

CREATE TABLE user_allowances (
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    resource TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files')),
    period   TEXT NOT NULL CHECK (period IN ('call', 'day', 'week', 'month', 'ever')),
    amount   INTEGER,
    PRIMARY KEY (user_id, resource, period)
) STRICT;

CREATE TABLE user_fields (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    key     TEXT NOT NULL,
    value   TEXT NOT NULL,
    PRIMARY KEY (user_id, key)
) STRICT;

-- Flags were stored as typed in M2; from now on they are lower case.
UPDATE OR IGNORE user_flags SET flag = lower(flag);
