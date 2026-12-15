-- D-83: a profile field shown only to the board's admins says 'admins',
-- not 'sysop'. SQLite can't change a CHECK, so the table is made again.
CREATE TABLE profile_fields_new (
    key      TEXT PRIMARY KEY,
    label    TEXT NOT NULL,
    kind     TEXT NOT NULL CHECK (kind IN ('text', 'paragraph', 'number', 'date', 'yes_no', 'choice')),
    choices  TEXT NOT NULL DEFAULT '',
    help     TEXT NOT NULL DEFAULT '',
    shown_to TEXT NOT NULL DEFAULT 'members' CHECK (shown_to IN ('members', 'admins')),
    position INTEGER NOT NULL
) STRICT;
INSERT INTO profile_fields_new (key, label, kind, choices, help, shown_to, position)
    SELECT key, label, kind, choices, help,
           CASE shown_to WHEN 'sysop' THEN 'admins' ELSE shown_to END, position
    FROM profile_fields;
DROP TABLE profile_fields;
ALTER TABLE profile_fields_new RENAME TO profile_fields;
