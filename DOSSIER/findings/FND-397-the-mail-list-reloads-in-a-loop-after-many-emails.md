<!-- dossier-format: 1 -->
# FND-397 · The mail list reloads in a loop after many emails left a folder

- kind: finding
- status: approved
- created: 2027-01-02T00:11:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T00:11:27+01:00 by reynan
- valid-from: 2027-01-02T00:11:27+01:00
- task: T-1595
- topic: mail
- history: 2027-01-02T00:11:27+01:00 reynan via reynan-claude: created
- history: 2027-01-02T00:11:27+01:00 reynan via reynan-claude: approved

## Observation

The memory of known list rows keeps 300 rows per folder, never forgets emails that left the folder and drops the lowest UIDs first. After many emails were moved or deleted the rows just read are dropped at once, so every read loads the previews again and asks for another read. Restarting Zephium empties the memory and stops it for the time being. Found in log and code; the memory's content was not seen.

## Evidence

zephium-diagnostics.log 2027-01-01 22:00 to 2027-01-02 00:10: new=45 known=5, previews asked=45 text=43 about every 2 s, 88 MB; crates/zephium-mail/src/row_memory.rs, engine.rs, desktop/src/mail.rs spawn_previews
