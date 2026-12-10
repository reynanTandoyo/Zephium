<!-- dossier-format: 1 -->
# DEC-066 · New-mail toasts stay count-only, with one Mark all read button

- kind: decision
- status: approved
- created: 2026-12-10T08:40:38+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-10T08:40:38+01:00 by reynan
- valid-from: 2026-12-10T08:40:38+01:00
- task: T-710
- topic: mail
- code: desktop/src/focus_alerts.rs, frame/src/domain/mail/unread.svelte.ts
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: created
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: approved

## Decision

New-mail toasts stay count-only (no sender, subject or body, so nothing leaks to the lock screen or Action Center). Clicking the toast opens Mail on the Inbox (exists), and the toast gets one Mark all read button that marks only the messages of that batch as read; the batch's message ids stay in the backend, never in the toast. No per-message Reply or Delete buttons.

## Reason

reynan (2026-12-10) left the choice to the agent and wants Mail and Calendar to simply work; count-only keeps the existing privacy rule while still saving a trip into Mail.

## Rejected

Per-message Reply/Delete buttons: need the sender or subject in the toast, which leaks mail on the lock screen. Sender only when unlocked: Windows offers no reliable per-toast lock-state switch.
