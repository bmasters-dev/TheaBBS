-- Profile fields the sysop defines (accounts.md §2a): what members fill
-- in about themselves beyond where they are and a line about them. The
-- values stay in `user_fields(user_id, key, value)`, as text: a number as
-- written (a paragraph may hold line breaks), a date as YYYY-MM-DD, yes/no as "yes" or "no", a choice as one
-- of `choices` (one per line). `shown_to` says who sees and searches a
-- field besides the member: 'members' or only 'sysop'.
CREATE TABLE profile_fields (
    key      TEXT PRIMARY KEY,
    label    TEXT NOT NULL,
    kind     TEXT NOT NULL CHECK (kind IN ('text', 'paragraph', 'number', 'date', 'yes_no', 'choice')),
    choices  TEXT NOT NULL DEFAULT '',
    help     TEXT NOT NULL DEFAULT '',
    shown_to TEXT NOT NULL DEFAULT 'members' CHECK (shown_to IN ('members', 'sysop')),
    position INTEGER NOT NULL
) STRICT;
