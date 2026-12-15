-- Add-ons' scheduled jobs (M7 step 7.4) run inside the board server, so
-- "run it now" from thea-conf or thea-admin is a request the server picks
-- up: `asked` is when it was asked, NULL when nothing waits. Add-on jobs'
-- rows are named `<add-on>.<job>`.
ALTER TABLE jobs ADD COLUMN asked INTEGER;
