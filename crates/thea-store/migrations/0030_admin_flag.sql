-- D-83: the flag that gives every admin power is `admin` now, not `sysop`.
-- Expressions still read `sysop` as `admin`; this renames what is stored,
-- and the plain `sysop` conditions the board wrote as defaults.
UPDATE OR IGNORE user_flags SET flag = 'admin' WHERE flag = 'sysop';
DELETE FROM user_flags WHERE flag = 'sysop';
UPDATE OR IGNORE template_flags SET flag = 'admin' WHERE flag = 'sysop';
DELETE FROM template_flags WHERE flag = 'sysop';
UPDATE OR IGNORE flag_definitions SET name = 'admin' WHERE name = 'sysop';
DELETE FROM flag_definitions WHERE name = 'sysop';
UPDATE permissions SET expression = 'admin' WHERE expression = 'sysop';
UPDATE chat_rooms SET access = 'admin' WHERE access = 'sysop';
