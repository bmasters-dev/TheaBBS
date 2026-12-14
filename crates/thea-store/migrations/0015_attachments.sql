-- Mail attachments (M5 step 5.7, data-model.md §3.9, e2e.md §4 step 4).
--
-- The board keeps sealed files only, by BLAKE3, in its attachments folder;
-- their names and keys are inside the letter's envelope. A file goes when
-- no letter and no upload in progress needs it any more.
CREATE TABLE mail_attachments (
    id      INTEGER PRIMARY KEY,
    mail_id INTEGER NOT NULL REFERENCES mail (id) ON DELETE CASCADE,
    size    INTEGER NOT NULL,
    hash    BLOB    NOT NULL
);
CREATE INDEX mail_attachments_by_mail ON mail_attachments (mail_id);
CREATE INDEX mail_attachments_by_hash ON mail_attachments (hash);

-- Sealed files uploaded for a letter not sent yet: `done` once every byte
-- is there and the hash checks. Sending the letter takes them; ones left
-- for a day are cleared away.
CREATE TABLE attachment_uploads (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    hash       BLOB    NOT NULL,
    size       INTEGER NOT NULL,
    done       INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, hash)
);
