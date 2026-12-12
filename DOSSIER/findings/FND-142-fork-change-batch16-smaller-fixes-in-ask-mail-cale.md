<!-- dossier-format: 1 -->
# FND-142 · Fork change: batch16 smaller fixes in Ask, Mail, Calendar, media and menus

- kind: finding
- status: approved
- created: 2026-12-12T02:09:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T02:09:01+01:00 by reynan
- valid-from: 2026-12-12T02:09:01+01:00
- task: T-773
- topic: upstream-sync
- history: 2026-12-12T02:09:01+01:00 reynan via reynan-claude: created
- history: 2026-12-12T02:09:01+01:00 reynan via reynan-claude: approved

## Observation

Fork-only frame/src/domain/mail/fan-out.ts (bounded reads, T-760) and frame/src/features/calendar/components/CalendarTitle.svelte (T-761). Upstream edits: crates/zephium-agentic/src/provider_transport/lead/models.rs (Claude Code efforts incl. haiku, Haiku 5.5 1M in the API catalog, T-775); crates/zephium-engine/src/host/media.rs and crates/zephium-app/src/shell/audio.rs (media watch re-armed on mute, T-771); frame/src/session/tools.svelte.ts (dock places the tool in a microtask, T-762); frame/src/features/assist/components/Composer.svelte (fixed meter slot, popover anchor, T-758/T-774), assist-session.svelte.ts (model window), frame/src/features/work/components/bar/ModelPicker.svelte (effort trigger classes); frame/src/shared/ui/Menu/Menu.svelte and popover.css (role=group with names, T-764). Fork files edited: zephium-cli-models (envelope in text, T-766), zephium-mail crypto gnupg.rs/colons.rs (gpg dir first on PATH, T-764), Mail and Calendar frame files (T-760, T-765, T-767, T-761).

## Evidence

Commits on fix/batch16 (2026-12-11/12); current file list from git diff --name-status upstream/main...HEAD.
