-- Two-step login (M3 step 3.6, accounts.md §2): the last code step used,
-- so each code works once.
ALTER TABLE users ADD COLUMN totp_last_step INTEGER;
