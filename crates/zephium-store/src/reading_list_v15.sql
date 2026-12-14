-- Fork (T-953): reading list (save for later) per profile, in `fork.sqlite`.
-- Capped at 1000 rows per profile (oldest dropped on insert). Private profiles
-- never reach the store.
CREATE TABLE reading_list (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id TEXT NOT NULL CHECK (length(CAST(profile_id AS BLOB)) BETWEEN 1 AND 64),
    url TEXT NOT NULL CHECK (
        length(CAST(url AS BLOB)) BETWEEN 1 AND 8192 AND instr(CAST(url AS BLOB), X'00') = 0
    ),
    title TEXT NOT NULL CHECK (
        length(CAST(title AS BLOB)) <= 512 AND instr(CAST(title AS BLOB), X'00') = 0
    ),
    added_at INTEGER NOT NULL CHECK (added_at >= 0),
    read_at INTEGER CHECK (read_at IS NULL OR read_at >= 0),
    UNIQUE (profile_id, url)
) STRICT;

CREATE INDEX reading_list_profile_added
    ON reading_list (profile_id, added_at DESC, id DESC);
