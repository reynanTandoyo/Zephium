-- Fork (T-989): outside AI apps connected to Zephium (`mcp_server_apps`) and the
-- activity log of their calls (`mcp_server_activity`), per profile, in
-- `fork.sqlite`. At most 10 apps per profile; the log keeps the newest 2000
-- rows per profile. The app key itself is never stored here (only a check
-- value); activity rows hold categories only, never arguments or content.
CREATE TABLE mcp_server_apps (
    id TEXT PRIMARY KEY CHECK (
        length(CAST(id AS BLOB)) = 24 AND id NOT GLOB '*[^0-9a-f]*'
    ),
    profile_id TEXT NOT NULL CHECK (length(CAST(profile_id AS BLOB)) BETWEEN 1 AND 64),
    kind TEXT NOT NULL CHECK (kind IN ('claude_code', 'claude_desktop', 'antigravity', 'other')),
    label TEXT NOT NULL CHECK (
        length(CAST(label AS BLOB)) BETWEEN 1 AND 64 AND instr(CAST(label AS BLOB), X'00') = 0
    ),
    key_check TEXT NOT NULL CHECK (length(CAST(key_check AS BLOB)) = 16),
    mail TEXT NOT NULL DEFAULT 'off' CHECK (mail IN ('off', 'read', 'change')),
    calendar TEXT NOT NULL DEFAULT 'off' CHECK (calendar IN ('off', 'read', 'change')),
    browse TEXT NOT NULL DEFAULT 'off' CHECK (browse IN ('off', 'read', 'change')),
    created_at INTEGER NOT NULL CHECK (created_at >= 0),
    last_used_at INTEGER CHECK (last_used_at IS NULL OR last_used_at >= 0)
) STRICT;

CREATE INDEX mcp_server_apps_profile
    ON mcp_server_apps (profile_id);

CREATE TABLE mcp_server_activity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id TEXT NOT NULL CHECK (length(CAST(profile_id AS BLOB)) BETWEEN 1 AND 64),
    at INTEGER NOT NULL CHECK (at >= 0),
    app_id TEXT NOT NULL CHECK (length(CAST(app_id AS BLOB)) = 24),
    area TEXT NOT NULL CHECK (length(CAST(area AS BLOB)) BETWEEN 1 AND 16),
    tool TEXT NOT NULL CHECK (length(CAST(tool AS BLOB)) BETWEEN 1 AND 64),
    risk TEXT NOT NULL CHECK (length(CAST(risk AS BLOB)) BETWEEN 1 AND 16),
    result TEXT NOT NULL CHECK (length(CAST(result AS BLOB)) BETWEEN 1 AND 64),
    duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0),
    undo TEXT CHECK (undo IS NULL OR length(CAST(undo AS BLOB)) <= 2048)
) STRICT;

CREATE INDEX mcp_server_activity_profile_at
    ON mcp_server_activity (profile_id, at DESC, id DESC);
