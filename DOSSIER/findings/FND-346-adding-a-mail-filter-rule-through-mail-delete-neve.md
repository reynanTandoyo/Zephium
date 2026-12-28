<!-- dossier-format: 1 -->
# FND-346 · Adding a mail filter rule through mail_delete never works: the rule's own action has the same name as the tool

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1429
- topic: ai-apps
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

Adding a mail filter rule through mail_delete never works: the rule's own action has the same name as the tool's action. app_groups.rs removes `action` from the call to choose the inner tool; mail_rule_add and mail_rule_change need their own `action`. conflicts() reports such a clash, but no test runs it over the real tools.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: mail_delete rule_add: argument action missing; the inner tool called directly worked
