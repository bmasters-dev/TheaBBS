-- D-83: the database says what the programs say. Columns and tables are
-- renamed (SQLite updates the indexes and the references to them); a
-- CHECK can't be changed, so three tables are made again. Old words that
-- people type are still read as the new ones by the programs.

ALTER TABLE users RENAME COLUMN handle TO username;
ALTER TABLE users RENAME COLUMN handle_key TO username_key;
ALTER TABLE users RENAME COLUMN first_call_at TO first_visit_at;
ALTER TABLE users RENAME COLUMN last_call_at TO last_visit_at;
ALTER TABLE users RENAME COLUMN calls TO visits;
ALTER TABLE users RENAME COLUMN sysop_note TO admin_note;

ALTER TABLE login_attempts RENAME TO sign_in_attempts;
DROP INDEX login_attempts_at;
CREATE INDEX sign_in_attempts_at ON sign_in_attempts (at);

ALTER TABLE retired_handles RENAME TO retired_usernames;
ALTER TABLE retired_usernames RENAME COLUMN handle_key TO username_key;

ALTER TABLE conferences RENAME TO forums;
ALTER TABLE topics RENAME COLUMN conference_id TO forum_id;
ALTER TABLE libraries RENAME COLUMN conference_id TO forum_id;
DROP INDEX topics_by_conference;
CREATE INDEX topics_by_forum ON topics (forum_id, last_post_at);

ALTER TABLE sysop_messages RENAME TO admin_messages;
ALTER TABLE admin_messages RENAME COLUMN from_handle TO from_username;
ALTER TABLE chat_lines RENAME COLUMN handle TO username;
ALTER TABLE mail RENAME COLUMN sender_handle TO sender_username;
ALTER TABLE mail_recipients RENAME COLUMN handle TO username;
ALTER TABLE activity_log RENAME COLUMN node TO connection;

-- Permissions: the forum scope was 'conference'.
CREATE TABLE permissions_new (
    scope       TEXT    NOT NULL CHECK (scope IN ('system', 'forum', 'library')),
    scope_id    INTEGER,
    permission  TEXT    NOT NULL,
    expression  TEXT    NOT NULL
);
INSERT INTO permissions_new (scope, scope_id, permission, expression)
    SELECT CASE scope WHEN 'conference' THEN 'forum' ELSE scope END, scope_id, permission, expression
    FROM permissions;
DROP TABLE permissions;
ALTER TABLE permissions_new RENAME TO permissions;
CREATE UNIQUE INDEX permissions_one ON permissions (scope, ifnull(scope_id, 0), permission);

-- Allowances: the period of one stay on the board was 'call'.
CREATE TABLE template_allowances_new (
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    resource    TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'view_files', 'ratio_bytes', 'ratio_files', 'ratio_free_bytes', 'ratio_free_files')),
    period      TEXT NOT NULL CHECK (period IN ('visit', 'day', 'week', 'month', 'ever')),
    amount      INTEGER,
    PRIMARY KEY (template_id, resource, period),
    CHECK (resource NOT LIKE 'ratio%' OR period = 'ever')
) STRICT;
INSERT INTO template_allowances_new (template_id, resource, period, amount)
    SELECT template_id, resource, CASE period WHEN 'call' THEN 'visit' ELSE period END, amount
    FROM template_allowances;
DROP TABLE template_allowances;
ALTER TABLE template_allowances_new RENAME TO template_allowances;

CREATE TABLE user_allowances_new (
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    resource TEXT NOT NULL CHECK (resource IN ('minutes', 'download_bytes', 'download_files', 'stream_bytes', 'view_files', 'ratio_bytes', 'ratio_files', 'ratio_free_bytes', 'ratio_free_files')),
    period   TEXT NOT NULL CHECK (period IN ('visit', 'day', 'week', 'month', 'ever')),
    amount   INTEGER,
    PRIMARY KEY (user_id, resource, period),
    CHECK (resource NOT LIKE 'ratio%' OR period = 'ever')
) STRICT;
INSERT INTO user_allowances_new (user_id, resource, period, amount)
    SELECT user_id, resource, CASE period WHEN 'call' THEN 'visit' ELSE period END, amount
    FROM user_allowances;
DROP TABLE user_allowances;
ALTER TABLE user_allowances_new RENAME TO user_allowances;

-- Activity kinds, as stored in the log and in the list of kinds kept.
UPDATE activity_log SET kind = CASE kind
    WHEN 'login' THEN 'sign_in'
    WHEN 'logout' THEN 'sign_out'
    WHEN 'bad_login' THEN 'bad_sign_in'
    WHEN 'new_user' THEN 'new_member'
    WHEN 'page_user' THEN 'chat_request'
    WHEN 'page_sysop' THEN 'admin_chat_request'
    ELSE kind END;
UPDATE settings SET value =
    replace(replace(replace(replace(replace(replace(value,
        '"login"', '"sign_in"'), '"logout"', '"sign_out"'), '"bad_login"', '"bad_sign_in"'),
        '"new_user"', '"new_member"'), '"page_user"', '"chat_request"'), '"page_sysop"', '"admin_chat_request"')
    WHERE key = 'activity.kinds';

-- Settings named with the old words.
UPDATE OR IGNORE settings SET key = 'chat.hours' WHERE key = 'paging.hours';
UPDATE OR IGNORE settings SET key = 'board.new_member_template' WHERE key = 'board.new_user_template';
UPDATE OR IGNORE settings SET key = 'board.reserved_usernames' WHERE key = 'board.reserved_handles';

-- The starter template for people who join, unless the board already has
-- one called "new member".
UPDATE templates SET name = 'new member'
    WHERE name = 'new user' AND NOT EXISTS (SELECT 1 FROM templates WHERE name = 'new member');
UPDATE settings SET value = '"new member"'
    WHERE key = 'board.new_member_template' AND value = '"new user"'
      AND EXISTS (SELECT 1 FROM templates WHERE name = 'new member');
