-- Profile pictures and reports (accounts.md §2, community moderation).
--
-- A member's picture, as the board made it from what they sent: a square
-- JPEG of 256 pixels, and a small one of 96 for lists such as Search.
CREATE TABLE user_pictures (
    user_id    INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    picture    BLOB NOT NULL,
    small      BLOB NOT NULL,
    changed_at INTEGER NOT NULL
) STRICT;

-- One member's report of something on the board, once each: `what` says
-- what kind of thing ('profile': `target` is the member's id), so other
-- kinds can follow without a new table.
CREATE TABLE reports (
    what     TEXT NOT NULL,
    target   INTEGER NOT NULL,
    reporter INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    reason   TEXT NOT NULL,
    at       INTEGER NOT NULL,
    PRIMARY KEY (what, target, reporter)
) STRICT;

-- What is hidden from members until the sysop looks at it: enough reports
-- put a row here, the sysop's "looks fine" takes it away.
CREATE TABLE hidden (
    what   TEXT NOT NULL,
    target INTEGER NOT NULL,
    since  INTEGER NOT NULL,
    PRIMARY KEY (what, target)
) STRICT;
