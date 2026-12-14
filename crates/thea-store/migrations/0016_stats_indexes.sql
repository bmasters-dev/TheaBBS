-- The sysop's statistics (D-60) read downloads, views and streams by time
-- and by file as well as by member.
CREATE INDEX file_downloads_by_time ON file_downloads (at);
CREATE INDEX file_downloads_by_file ON file_downloads (file_id, at);
CREATE INDEX media_charges_by_time ON media_charges (at);
CREATE INDEX media_charges_by_file ON media_charges (file_id, at);
