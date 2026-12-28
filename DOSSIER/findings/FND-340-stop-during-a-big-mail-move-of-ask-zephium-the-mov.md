<!-- dossier-format: 1 -->
# FND-340 · Stop during a big mail move of Ask Zephium: the moved mails are in Trash, but th

- kind: finding
- status: approved
- created: 2026-12-28T03:18:21+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T03:18:21+01:00 by reynan
- valid-from: 2026-12-28T03:18:21+01:00
- task: T-1416
- topic: mail
- history: 2026-12-28T03:18:21+01:00 reynan via reynan-claude: created
- history: 2026-12-28T03:18:21+01:00 reynan via reynan-claude: approved

## Observation

Stop during a big mail move of Ask Zephium: the moved mails are in Trash, but the card stays on running, without a number and without Undo

## Evidence

Live check of cycle 2 on 2026-12-28 with 60 own test mails, twice (Stop at once and after 1.1 s): 50 moved, card state running, no undo record. Cause: the lookup of the new places by Message-ID (57 ms per mail) runs before the part is counted.
