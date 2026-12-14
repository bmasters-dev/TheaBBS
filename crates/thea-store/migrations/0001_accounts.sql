-- Accounts for M2 (docs/data-model.md §3.1, §3.2, §3.10). Times are Unix
-- seconds, UTC. Later milestones add columns and tables in new migrations.

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL              -- JSON
) STRICT;

-- Membership templates: only the name until M3 adds allowances and flags.
CREATE TABLE templates (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
) STRICT;

CREATE TABLE users (
    id                   INTEGER PRIMARY KEY,
    handle               TEXT NOT NULL,
    handle_key           TEXT NOT NULL UNIQUE,   -- lower case, spaces collapsed
    real_name            TEXT,
    email                TEXT,
    password_hash        TEXT NOT NULL,          -- Argon2id, PHC string
    must_change_password INTEGER NOT NULL DEFAULT 0,
    totp_secret          BLOB,                   -- encrypted; M3
    status               TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'locked', 'deleted')),
    created_at           INTEGER NOT NULL,
    first_call_at        INTEGER,
    last_call_at         INTEGER,
    calls                INTEGER NOT NULL DEFAULT 0,
    expires_at           INTEGER,
    template_id          INTEGER REFERENCES templates (id),
    language             TEXT,
    time_zone            TEXT,
    birth_date           TEXT,
    location             TEXT,
    about                TEXT,
    sysop_note           TEXT,
    uploads              INTEGER NOT NULL DEFAULT 0,
    upload_bytes         INTEGER NOT NULL DEFAULT 0,
    downloads            INTEGER NOT NULL DEFAULT 0,
    download_bytes       INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE user_flags (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    flag    TEXT NOT NULL,
    PRIMARY KEY (user_id, flag)
) STRICT;

CREATE TABLE auth_tokens (
    id           INTEGER PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    hash         BLOB NOT NULL UNIQUE,           -- BLAKE3 of the token
    created_at   INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL,
    trusted      INTEGER NOT NULL DEFAULT 0,     -- issued after a two-step login
    label        TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE login_attempts (
    at      INTEGER NOT NULL,
    user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    address TEXT NOT NULL,
    ok      INTEGER NOT NULL
) STRICT;
CREATE INDEX login_attempts_at ON login_attempts (at);
