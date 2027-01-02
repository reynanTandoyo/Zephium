<!-- dossier-format: 1 -->
# FND-408 · Merged AI tools show argument texts, never the single tools' descriptions

- kind: finding
- status: approved
- created: 2027-01-02T03:30:49+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T03:30:49+01:00 by reynan
- valid-from: 2027-01-02T03:30:49+01:00
- task: T-1585
- topic: ai-apps
- history: 2027-01-02T03:30:49+01:00 reynan via reynan-claude: created
- history: 2027-01-02T03:30:49+01:00 reynan via reynan-claude: approved

## Observation

Ask Zephium and the outside connections get one tool per group. group_tool in crates/zephium-work-composition/src/page_assist/app_groups.rs passes on the group text, the action signatures and the argument schemas; the long description of each single tool is not sent. What a model must know (search words, day or time forms) therefore belongs in the description of the argument. When two actions of a group share an argument, only the first description is kept, so both must carry the same text. This round's longer texts took the start to 4062 tokens (limit 3900); slim now also leaves out length limits of copied ids and of dates, lists that may not be empty, empty required lists and closed-object marks. The limit was not changed.

## Evidence

phase run test 1 of cycle-20270101T232059Z, contract_tests ask_starts_within_its_token_budget; commit 88691c65
