-- Fork (T-792): an Ask Zephium conversation the person archived. It leaves the
-- history lists and the open chat tabs and is listed under Archived until it
-- is unarchived or deleted. Only a flag: no conversation text lives here.

ALTER TABLE assist_chat_meta ADD COLUMN archived INTEGER NOT NULL DEFAULT 0
    CHECK (archived IN (0, 1));
