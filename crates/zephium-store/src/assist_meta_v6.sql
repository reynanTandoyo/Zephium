-- Fork (T-436): what the upstream `chats` table does not hold for a saved Ask
-- Zephium conversation: the AI app and model that answered, a pin and a custom
-- title. Application-wide, in the fork database, keyed by profile and chat id.
-- No conversation text lives here, and no secret: only short labels.

CREATE TABLE assist_chat_meta (
    profile_id TEXT NOT NULL CHECK (length(CAST(profile_id AS BLOB)) BETWEEN 1 AND 64),
    chat_id TEXT NOT NULL CHECK (
        length(CAST(chat_id AS BLOB)) BETWEEN 1 AND 40 AND chat_id NOT GLOB '*[^A-Za-z0-9-]*'
    ),
    app TEXT NOT NULL DEFAULT '' CHECK (length(CAST(app AS BLOB)) <= 64),
    model TEXT NOT NULL DEFAULT '' CHECK (length(CAST(model AS BLOB)) <= 64),
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    title TEXT NOT NULL DEFAULT '' CHECK (length(CAST(title AS BLOB)) <= 200),
    PRIMARY KEY (profile_id, chat_id)
) STRICT, WITHOUT ROWID;
