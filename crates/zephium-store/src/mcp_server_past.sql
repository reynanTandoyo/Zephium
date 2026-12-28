-- Fork (T-1397): the permission each outside AI app has for the browser history
-- and downloads (`mcp_server_apps.past`). Apps connected before this version
-- read as `ask`.
ALTER TABLE mcp_server_apps ADD COLUMN past TEXT NOT NULL DEFAULT 'ask'
    CHECK (past IN ('off', 'ask', 'allowed'));
