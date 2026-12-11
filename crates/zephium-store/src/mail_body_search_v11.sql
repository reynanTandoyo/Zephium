-- Fork (T-712): the words of decrypted mail, for local search, only while
-- the person has switched it on (app setting `mail.crypto.search`, off by
-- default). Contentless FTS5: no text is stored, but the indexed words can
-- be read back from the index, which is why it is opt-in. Keyed by the
-- message's row in mail_search_map; the trigger drops a message's words
-- whenever its map row goes (account removed, folder pruned, cache cleared).
CREATE VIRTUAL TABLE mail_body_search USING fts5(
    body,
    tokenize='unicode61 remove_diacritics 2',
    content='',
    contentless_delete=1
);

CREATE TRIGGER mail_body_search_unmap AFTER DELETE ON mail_search_map
BEGIN
    DELETE FROM mail_body_search WHERE rowid = old.rowid;
END;
