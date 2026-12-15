-- Add-ons (M7, addons.md, D-80): what the board knows of each add-on in
-- its `addons` folder, what the sysop granted it, its settings, and its
-- own notes.
--
-- `granted` is the capabilities granted, by name, separated by spaces
-- ("ui users.credits"). An add-on runs only when it is on and every
-- capability it uses is granted. `problem` says why it is not running,
-- for the sysop ('' when it runs or is off).
CREATE TABLE addons (
    name       TEXT PRIMARY KEY,
    version    TEXT NOT NULL,
    granted    TEXT NOT NULL DEFAULT '',
    enabled    INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    installed  INTEGER NOT NULL,
    problem    TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE addon_settings (
    addon  TEXT NOT NULL REFERENCES addons(name) ON DELETE CASCADE,
    key    TEXT NOT NULL,
    value  TEXT NOT NULL,
    PRIMARY KEY (addon, key)
) STRICT;

-- An add-on's notes for the board as a whole.
CREATE TABLE addon_notes (
    addon  TEXT NOT NULL REFERENCES addons(name) ON DELETE CASCADE,
    key    TEXT NOT NULL,
    value  TEXT NOT NULL,
    PRIMARY KEY (addon, key)
) STRICT;

-- An add-on's notes about one member: they go with the member.
CREATE TABLE addon_member_notes (
    addon    TEXT NOT NULL REFERENCES addons(name) ON DELETE CASCADE,
    user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    key      TEXT NOT NULL,
    value    TEXT NOT NULL,
    PRIMARY KEY (addon, user_id, key)
) STRICT;
