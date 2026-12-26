<!-- dossier-format: 1 -->
# LES-020 · Part numbers of a mail differ between the IMAP server's BODYSTRUCTURE (1-based o

- kind: lesson
- status: approved
- created: 2026-12-13T21:39:28+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-749
- topic: mail
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-13T21:39:28+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

Part numbers of a mail differ between the IMAP server's BODYSTRUCTURE (1-based over attachments and calendar parts) and mail_parser's attachment index; never pass a part number from one to the other. Look a part up by content (or by the same path that produced the number).

## Valid for

zephium-mail, any code that reads a part of a stored message twice

## Evidence

T-749: the DKIM check got reason=no_part for a Google invitation whose part the card had read fine; fixed by comparing every calendar part (e50fae856).
