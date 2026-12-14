-- Private mail (M4 step 4.8, data-model.md §3.9, e2e.md §4).
--
-- The server keeps what it needs to deliver: sender, recipients, time and
-- size. Subject and body are inside `envelope`, which only the sender and
-- the recipients can open.
CREATE TABLE mail (
    id INTEGER PRIMARY KEY,
    -- NULL for mail the board wrote, or once the sender's account is gone.
    sender_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    -- Kept so the letter still shows who sent it after that.
    sender_handle TEXT NOT NULL,
    sent_at INTEGER NOT NULL,
    size INTEGER NOT NULL,
    envelope BLOB NOT NULL,
    from_system INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX mail_sender ON mail (sender_id, sent_at);

-- Who a letter was addressed to, for showing "to".
CREATE TABLE mail_recipients (
    mail_id INTEGER NOT NULL REFERENCES mail(id) ON DELETE CASCADE,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    handle TEXT NOT NULL
);
CREATE INDEX mail_recipients_mail ON mail_recipients (mail_id);

-- Each person's own copy: the sender's in `sent`, each recipient's in
-- `inbox`, moved to `archive` at will. Deleting a copy removes the row;
-- the letter goes when no copy is left.
CREATE TABLE mail_boxes (
    id INTEGER PRIMARY KEY,
    mail_id INTEGER NOT NULL REFERENCES mail(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    folder TEXT NOT NULL CHECK (folder IN ('inbox', 'sent', 'archive')),
    read_at INTEGER
);
CREATE INDEX mail_boxes_user ON mail_boxes (user_id, folder, mail_id);

-- Mail the board wrote to someone who has no keys yet. It is sealed and
-- delivered when they make keys. Only the board's own words wait here, in
-- plain text: never anything a member wrote.
CREATE TABLE mail_waiting (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    subject TEXT NOT NULL,
    body BLOB NOT NULL
);
CREATE INDEX mail_waiting_user ON mail_waiting (user_id);
