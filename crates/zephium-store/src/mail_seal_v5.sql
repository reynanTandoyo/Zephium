-- Fork (T-055): cached bodies are sealed; plain bodies and snippets are dropped;
-- the connection's secure_delete overwrites freed cells.
UPDATE mail_messages SET
    snippet = '',
    body_text = NULL,
    body_html = NULL,
    body_attachments_json = NULL,
    body_truncated = 0,
    body_bytes = 0,
    body_cached_at = NULL;

ALTER TABLE mail_messages DROP COLUMN body_text;
ALTER TABLE mail_messages DROP COLUMN body_html;
ALTER TABLE mail_messages DROP COLUMN body_attachments_json;
ALTER TABLE mail_messages DROP COLUMN body_truncated;
ALTER TABLE mail_messages ADD COLUMN body_sealed BLOB CHECK (body_sealed IS NULL OR length(body_sealed) BETWEEN 29 AND 8388608);
