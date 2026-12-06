-- Fork (T-550, Ask Zephium v2): chats that stay until the person deletes them.
-- One row per session, one row per message (JSON text) and one row per
-- compaction checkpoint. Application-wide, in the fork database, keyed by
-- profile and chat id. Bounds are enforced here as well as in the store.
-- No secret lives here; the title, pin, AI app and model stay in
-- assist_chat_meta (v6).

CREATE TABLE assist_sessions (
    profile_id TEXT NOT NULL CHECK (length(CAST(profile_id AS BLOB)) BETWEEN 1 AND 64),
    chat_id TEXT NOT NULL CHECK (
        length(CAST(chat_id AS BLOB)) BETWEEN 1 AND 40 AND chat_id NOT GLOB '*[^A-Za-z0-9-]*'
    ),
    space TEXT NOT NULL DEFAULT '' CHECK (length(CAST(space AS BLOB)) <= 128),
    title TEXT NOT NULL DEFAULT '' CHECK (length(CAST(title AS BLOB)) <= 200),
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    tab_pos INTEGER CHECK (tab_pos IS NULL OR tab_pos BETWEEN 0 AND 1023),
    permission_mode TEXT CHECK (
        permission_mode IS NULL OR permission_mode IN ('always_ask', 'always_allow')
    ),
    message_count INTEGER NOT NULL DEFAULT 0 CHECK (message_count BETWEEN 0 AND 200000),
    PRIMARY KEY (profile_id, chat_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE assist_messages (
    profile_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    idx INTEGER NOT NULL CHECK (idx BETWEEN 0 AND 199999),
    body TEXT NOT NULL CHECK (length(CAST(body AS BLOB)) <= 1048576),
    PRIMARY KEY (profile_id, chat_id, idx),
    FOREIGN KEY (profile_id, chat_id) REFERENCES assist_sessions (profile_id, chat_id)
        ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

CREATE TABLE assist_compactions (
    profile_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    up_to_idx INTEGER NOT NULL CHECK (up_to_idx BETWEEN 0 AND 200000),
    summary TEXT NOT NULL CHECK (length(CAST(summary AS BLOB)) <= 16384),
    tokens INTEGER NOT NULL DEFAULT 0 CHECK (tokens >= 0),
    created_ms INTEGER NOT NULL,
    PRIMARY KEY (profile_id, chat_id, up_to_idx),
    FOREIGN KEY (profile_id, chat_id) REFERENCES assist_sessions (profile_id, chat_id)
        ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

CREATE INDEX idx_assist_sessions_tabs
    ON assist_sessions (profile_id, tab_pos) WHERE tab_pos IS NOT NULL;
CREATE INDEX idx_assist_sessions_updated
    ON assist_sessions (profile_id, updated_ms DESC);
