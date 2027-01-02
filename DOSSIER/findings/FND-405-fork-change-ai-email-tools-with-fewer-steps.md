<!-- dossier-format: 1 -->
# FND-405 · Fork change: AI email tools with fewer steps

- kind: finding
- status: approved
- created: 2027-01-02T02:12:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T02:12:40+01:00 by reynan
- valid-from: 2027-01-02T02:12:40+01:00
- task: T-1611
- topic: upstream-sync
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: created
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: approved

## Observation

mail_open_now reads the email open in Mail (command mail_open_set keeps only its three ids in memory; Ask Zephium gets a one-line hint beside the question). mail_search takes up to 100 emails, names account and folder once, can show the beginning of each email, and takes an account alone; mail_search_server answers in the same form. refs take {account, folder, uids}; the old form still works. Accounts and folders may be named by address, name or role. mail_read takes up to five emails. For Claude Code the tool list stands in the system text, so each step reuses it.

## Evidence

milestone T-1597, docs/fork-ai-tools.md
