-- A removed member's activity-log entries lose their user (ON DELETE SET
-- NULL), which made them look like the board's own (the guide test's
-- C10). `former` marks them, so they read as by a former member.
ALTER TABLE activity_log ADD COLUMN former INTEGER NOT NULL DEFAULT 0 CHECK (former IN (0, 1));
