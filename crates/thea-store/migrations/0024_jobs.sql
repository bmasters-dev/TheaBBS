-- The scheduler (M6 step 6.6): the board's built-in jobs, each with its
-- timetable and how its last run went. A row is made for each job the
-- first time the board sees it; the names are the jobs' own.
--
-- `every` is 'hour', 'day', 'week' or 'month'; `minute` is the minute of
-- the hour (hour) or of the day (the rest); `day` the weekday, 0 being
-- Monday (week), or the day of the month, 1 to 28 (month).
CREATE TABLE jobs (
    name      TEXT PRIMARY KEY,
    enabled   INTEGER NOT NULL DEFAULT 1,
    every     TEXT NOT NULL CHECK (every IN ('hour', 'day', 'week', 'month')),
    minute    INTEGER NOT NULL CHECK (minute BETWEEN 0 AND 1439),
    day       INTEGER NOT NULL DEFAULT 0 CHECK (day BETWEEN 0 AND 28),
    since     INTEGER NOT NULL,
    last_run  INTEGER,
    last_ok   INTEGER NOT NULL DEFAULT 1,
    last_text TEXT NOT NULL DEFAULT ''
) STRICT;
