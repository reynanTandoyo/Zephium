<!-- dossier-format: 1 -->
# FND-264 · Fork change: approval card, notice and agent tab badge on screen (T-1078, T-1085, T-1094, T-1182)

- kind: finding
- status: approved
- created: 2026-12-24T20:36:52+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T20:36:52+01:00 by reynan
- valid-from: 2026-12-24T20:36:52+01:00
- task: T-1078
- topic: upstream-sync
- history: 2026-12-24T20:36:52+01:00 reynan via reynan-claude: created
- history: 2026-12-24T20:36:52+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: frame/src/features/mcp-approval/, frame/src/domain/mcp-server/approvals.svelte.ts and agent-tabs.svelte.ts. Edits to files upstream also has: frame/src/app/browser/Shell.svelte (starts McpApprovals, opens the float card once per request, mounts ApprovalNotice and ApprovalWaiting), frame/src/app/float/FloatApp.svelte (kind approval, 420px), frame/src/features/tabs/components/TabRow.svelte (badge and Stop), frame/src/shared/ipc/native-events.ts, desktop/src/float_card.rs (refuses an approval card while another app is in front). Merge note: the card must stay in the float window, because pages are native views above the frame.
