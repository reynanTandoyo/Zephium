<!-- dossier-format: 1 -->
# FND-097 · Fork change: Mail AI frontend: Ask panel start, notice, toolbar button (T-453, T-454)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-453
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail AI frontend: Ask panel start, notice, toolbar button (T-453, T-454)

`frame/src/features/assist/lib/assist-session.svelte.ts` (`askMail`: preset text, `mail` attachment with typed ids only, new conversation when the current one has messages, `mail_notice_required` answered by the notice card), `frame/src/features/assist/components/AssistPanel.svelte` (takes `askRequest`, `MailNotice` in a zero-height `.mail-layer`, resends only after `mailNotice.accept`), `frame/src/features/mail/components/MailPage.svelte` (Ask AI `Menu` in a fixed 28px `.ask-slot`, shown with AI on, an AI app ready and outside a private window), `assist_mail_menu_*` keys in `frame/messages/*.json`, tests `MailAsk`, `MailAskButton`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
