-- Permissions (M3 step 3.7, data-model.md §3.6): one expression per
-- permission and scope. scope_id is NULL at system scope.
CREATE TABLE permissions (
    scope       TEXT    NOT NULL CHECK (scope IN ('system', 'conference', 'library')),
    scope_id    INTEGER,
    permission  TEXT    NOT NULL,
    expression  TEXT    NOT NULL
);
CREATE UNIQUE INDEX permissions_one ON permissions (scope, ifnull(scope_id, 0), permission);
