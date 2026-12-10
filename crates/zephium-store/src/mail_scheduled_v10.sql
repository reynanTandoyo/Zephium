-- Fork (T-706): messages scheduled to be sent later. The whole message is
-- sealed with the scheduled-mail key (AES-256-GCM, the id as associated
-- data); only the account, the time and the retry state are readable.
CREATE TABLE mail_scheduled (
    id TEXT NOT NULL PRIMARY KEY CHECK (length(CAST(id AS BLOB)) BETWEEN 1 AND 64),
    account_id TEXT NOT NULL REFERENCES mail_accounts(id) ON DELETE CASCADE,
    send_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 1000),
    failure TEXT CHECK (failure IS NULL OR length(CAST(failure AS BLOB)) BETWEEN 1 AND 32),
    draft_sealed BLOB NOT NULL CHECK (length(draft_sealed) BETWEEN 29 AND 83886080)
) STRICT, WITHOUT ROWID;

CREATE INDEX idx_mail_scheduled_due ON mail_scheduled(send_at);
