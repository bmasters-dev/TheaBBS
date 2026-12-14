-- Time on the board (M6 step 6.2): one row per minute a member's clock
-- ran, so a day, week or month is the sum of rows since it began.
-- Guests share one account and are counted per call, in memory.
CREATE TABLE time_used (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    seconds INTEGER NOT NULL
);
CREATE INDEX time_used_by_user ON time_used (user_id, at);
