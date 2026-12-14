-- Removing a member (#62, accounts.md §8): their handle is held for a
-- while, so nobody can join as them straight away and pass for them.
-- Only the handle's key and the end of the hold are kept; rows past
-- `until` mean nothing and are pruned.
CREATE TABLE retired_handles (
    handle_key TEXT PRIMARY KEY,
    until      INTEGER NOT NULL
) STRICT;
