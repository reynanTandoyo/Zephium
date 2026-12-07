-- Fork (T-637): optional opaque CLI session id on assist_chat_meta for resuming
-- non-mail, non-private Ask conversations across restarts. Never logged.

ALTER TABLE assist_chat_meta ADD COLUMN cli_session_id TEXT NOT NULL DEFAULT ''
    CHECK (length(CAST(cli_session_id AS BLOB)) <= 128);
