-- Upload moderation and earned credit (D-61, plan-m5.md 5.9).
--
-- `look` is a 64-bit "looks like" fingerprint (a difference hash) of the
-- file's thumbnail, worked out when first needed, so moderators can be told
-- an upload resembles a file already there.
ALTER TABLE files ADD COLUMN look INTEGER;

-- Credit an uploader earned when another member downloaded their file:
-- once per member and file, up to the board's cap per file. The credit
-- itself is a negative charge in `file_downloads`, as before.
CREATE TABLE upload_credits (
    file_id       INTEGER NOT NULL REFERENCES files (id) ON DELETE CASCADE,
    downloader_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    at            INTEGER NOT NULL,
    bytes         INTEGER NOT NULL,
    PRIMARY KEY (file_id, downloader_id)
);
