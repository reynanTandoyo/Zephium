<!-- dossier-format: 1 -->
# DEC-028 · Integrate Microsoft Teams calls via the Teams Essential tab, not a dedicated mode

- kind: decision
- status: approved
- created: 2026-12-07T00:20:18+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-07T00:20:18+01:00 by reynan
- valid-from: 2026-12-07T00:20:18+01:00
- task: T-602
- standing: yes
- topic: calendar,modes
- revisit-if: Microsoft offers a free client-side Teams calling API or corporate Conditional Access blocks Teams web calls in WebView2.
- code: crates/zephium-app/src/shell/kept_sites.rs, crates/zephium-calendar/src/reminders.rs, desktop/src/focus_alerts.rs, frame/src/domain/calendar-agenda/meeting.ts, frame/src/domain/calendar-agenda/today.svelte.ts, frame/src/features/essentials/components/EssentialTile.svelte
- history: 2026-12-07T00:20:18+01:00 reynan via reynan-claude: created
- history: 2026-12-07T00:20:18+01:00 reynan via reynan-claude: approved

## Decision

Microsoft Teams calls are integrated by keeping Teams in Essentials and routing call actions (Calendar Join, reminder toast Join, keep-alive for incoming calls, and a cross-mode active-call rail indicator) to that Teams Essential tab, with an optional msteams:// desktop-app fallback setting. Do not build a native Teams calling client or a dedicated Teams mode.

## Reason

Both Teams desktop and Teams web are closed source with no open calling protocol; Microsoft Graph Calling API is for server-side bots only and ACS Teams interop bills per participant-minute and requires corporate Entra admin consent. On Windows, Zephium runs WebView2 (the same engine as new Teams), so reusing the Teams Essential tab gives full calls with minimal upstream-merge surface while Zephium Calendar remains the single calendar UI.

## Rejected

Dedicated Teams/Calls mode next to Browse/Work/Mail/Calendar (extra mode/host surface for the same WebView2 page); native Teams media client via ACS or Graph Calling API (per-minute billing, corporate admin consent, bot-only API); injecting CSS to hide Teams web's own Calendar button (fragile against Microsoft DOM changes).
