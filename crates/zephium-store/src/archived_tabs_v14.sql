-- Fork (T-954): auto-archived idle tabs per profile, searchable via FTS5.
-- Application-wide, in the fork database (`fork.sqlite`), capped at 2000 rows
-- per profile (oldest dropped on insert). Private profiles never reach the store.
CREATE TABLE archived_tabs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id TEXT NOT NULL CHECK (length(CAST(profile_id AS BLOB)) BETWEEN 1 AND 64),
    space_id TEXT NOT NULL CHECK (length(CAST(space_id AS BLOB)) BETWEEN 1 AND 64),
    url TEXT NOT NULL CHECK (
        length(CAST(url AS BLOB)) BETWEEN 1 AND 8192 AND instr(CAST(url AS BLOB), X'00') = 0
    ),
    title TEXT NOT NULL CHECK (
        length(CAST(title AS BLOB)) <= 512 AND instr(CAST(title AS BLOB), X'00') = 0
    ),
    archived_at INTEGER NOT NULL CHECK (archived_at >= 0)
) STRICT;

CREATE INDEX archived_tabs_profile_time
    ON archived_tabs (profile_id, archived_at DESC, id DESC);

CREATE VIRTUAL TABLE archived_tabs_fts USING fts5(
    title,
    url,
    content='archived_tabs',
    content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER archived_tabs_ai AFTER INSERT ON archived_tabs BEGIN
    INSERT INTO archived_tabs_fts(rowid, title, url) VALUES (new.id, new.title, new.url);
END;

CREATE TRIGGER archived_tabs_ad AFTER DELETE ON archived_tabs BEGIN
    INSERT INTO archived_tabs_fts(archived_tabs_fts, rowid, title, url)
    VALUES ('delete', old.id, old.title, old.url);
END;

CREATE TRIGGER archived_tabs_au AFTER UPDATE ON archived_tabs BEGIN
    INSERT INTO archived_tabs_fts(archived_tabs_fts, rowid, title, url)
    VALUES ('delete', old.id, old.title, old.url);
    INSERT INTO archived_tabs_fts(rowid, title, url) VALUES (new.id, new.title, new.url);
END;
