-- Full-text search over forum messages (plan-m5.md 5.6, content.md §7):
-- the topic's title and the body as plain text, with the message's id as
-- rowid. Kept by the store; messages written before this are indexed when
-- the board opens.
CREATE VIRTUAL TABLE messages_fts USING fts5 (title, body);
