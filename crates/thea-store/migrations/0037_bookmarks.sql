-- D-118: each member's bookmarks, in categories they make. A bookmark
-- with no category is in "Unsorted". Rows with no member (user_id NULL)
-- are the starter set the admin keeps, copied to each new member.
-- `kind` is what the bookmark opens (screen, forum, topic, message,
-- library, file, document, chat) and `target` its name or id, as text.

CREATE TABLE bookmark_categories (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    sort_order INTEGER NOT NULL
);
CREATE INDEX bookmark_categories_by_user ON bookmark_categories (user_id, sort_order);

CREATE TABLE bookmarks (
    id          INTEGER PRIMARY KEY,
    user_id     INTEGER REFERENCES users (id) ON DELETE CASCADE,
    category_id INTEGER REFERENCES bookmark_categories (id) ON DELETE SET NULL,
    kind        TEXT NOT NULL,
    target      TEXT NOT NULL,
    label       TEXT NOT NULL,
    sort_order  INTEGER NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX bookmarks_by_user ON bookmarks (user_id, category_id, sort_order);
