-- The sysop's switch for moderation (D-62).
--
-- `moderated` 1: callers' uploads wait for a moderator before others see
-- them (D-61); 0: they are approved at once. Every library starts moderated.
ALTER TABLE libraries ADD COLUMN moderated INTEGER NOT NULL DEFAULT 1;

-- Members holding this flag are trusted: their uploads are approved at
-- once in every library.
INSERT OR IGNORE INTO flag_definitions (name, description, granted_to_all, screen_settable)
VALUES ('trusted_uploader', 'Uploads skip moderation: approved at once', 0, 0);
