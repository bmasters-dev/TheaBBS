-- #128: wrong sign-in tries, kept in the database rather than the board's
-- memory, so thea-admin can show and lift a lock and a restart doesn't. A
-- username is locked only from the address that tried it.

CREATE TABLE sign_in_failures (
    address TEXT    NOT NULL,
    account TEXT    NOT NULL,
    at      INTEGER NOT NULL
);
CREATE INDEX sign_in_failures_by_name ON sign_in_failures (account, address, at);
CREATE INDEX sign_in_failures_by_address ON sign_in_failures (address, at);
CREATE INDEX sign_in_failures_by_time ON sign_in_failures (at);
