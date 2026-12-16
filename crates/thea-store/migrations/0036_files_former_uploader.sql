-- A removed member's uploads lose their uploader (ON DELETE SET NULL),
-- which made them look like files found on disk, "by the admin" (the
-- guide test's A3). `uploader_former` marks them, so they read as by a
-- former member, as their posts do.
ALTER TABLE files ADD COLUMN uploader_former INTEGER NOT NULL DEFAULT 0 CHECK (uploader_former IN (0, 1));
