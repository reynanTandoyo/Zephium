-- Fork (T-413): local FTS5 search index over cached mail headers (subject,
-- sender, recipients). Never stores snippets or bodies (kept sealed since v5).
CREATE TABLE mail_search_map (
    rowid INTEGER PRIMARY KEY,
    account_id TEXT NOT NULL,
    folder TEXT NOT NULL,
    uid INTEGER NOT NULL,
    UNIQUE (account_id, folder, uid)
);

CREATE VIRTUAL TABLE mail_search USING fts5(
    subject,
    sender,
    recipients,
    tokenize='unicode61 remove_diacritics 2',
    content='',
    contentless_delete=1
);
