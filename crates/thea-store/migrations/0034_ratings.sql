-- D-105: star ratings for pictures, videos and music. One row per member
-- and file; a file's rating is the average over its rows. A member's
-- ratings go with their account, and a file's with the file.

CREATE TABLE file_ratings (
    file_id INTEGER NOT NULL REFERENCES files (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    stars   INTEGER NOT NULL CHECK (stars BETWEEN 1 AND 5),
    at      INTEGER NOT NULL,
    PRIMARY KEY (file_id, user_id)
);
CREATE INDEX file_ratings_by_user ON file_ratings (user_id);
