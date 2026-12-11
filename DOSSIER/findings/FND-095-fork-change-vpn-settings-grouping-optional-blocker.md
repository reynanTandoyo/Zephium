<!-- dossier-format: 1 -->
# FND-095 · Fork change: VPN, Settings grouping, optional blocker lists, Protection view, blocker extensions audit, Launcher expansi...

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-250
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: VPN, Settings grouping, optional blocker lists, Protection view, blocker extensions audit, Launcher expansion, local PDF reader & toolkit (T-250 to T-254, T-256, T-257)

`docs/fork-vpn.md`, `docs/fork-blocker-extensions.md`, `docs/fork-blocker-lists.md`, `docs/fork-pdf-reader.md`; Settings grouping (`T-251`): `frame/src/features/settings/lib/settings-model.ts` (App group at top after Features: `general`, `appearance`, `privacy`, `performance`, `profiles`, `shortcuts`, `about`; Browser group: `tabs`, `newtab`, `search`); VPN: `frame/src/domain/extensions/vpn-extensions.ts`, `frame/src/features/settings/components/VpnGroup.svelte`, `frame/src/features/onboarding/{lib/vpn.svelte.ts,components/steps/Vpn.svelte}` + `flow.ts`/`camera.ts`/`Onboarding.svelte`/`PrivacyPage.svelte`; Optional blocker lists: `OptionalFilter` in `crates/zephium-update-transport/src/official_filters.rs`, `crates/zephium-blocker-update/src/optional_lists.rs`, `StaticPolicyCatalog::with_extra_sources` in `crates/zephium-blocker/src/worker.rs`, `ManagedBlocker::apply_optional_lists` in `crates/zephium-blocker-service/src/lib.rs`, 6 `blocker.list.*` preferences in `crates/zephium-core/src/preferences.rs` & `frame/src/domain/preferences/preferences.svelte.ts`, switches in `ProtectionControls.svelte` & `catalog.ts`; Protection view: `crates/zephium-blocker/src/protection.rs`, `ProtectionSummaryView` in `crates/zephium-ipc/src/lib.rs`, `blocker_protection_summary` in `desktop/src/lib.rs`, `frame/src/domain/blocker/protection.svelte.ts`, `frame/src/features/settings/components/ProtectionView.svelte`; Launcher: `crates/zephium-app/src/shell/search.rs` (Work commands, `settings.section.*`, closed kept-sites), `frame/src/features/search/lib/settings-index.ts`, `extraRows` in `LauncherPanel.svelte` & `search-surface.svelte.ts`; Local PDF reader: `desktop/src/pdf.rs` (`pdf_*` IPC), `frame/src/features/pdf/` (`PdfViewer.svelte`, `PdfPreview.svelte` (T-708, read-only page view used by Mail), `PdfTabGroup.svelte`, `paper-mode.ts`, `pdf-marking.ts`, `pdf-tools.ts`, `pdf-host.ts`) with `pdfjs-dist` (Apache-2.0) and `pdf-lib` (MIT; loaded on the first tool call, so importing `$features/pdf` does not carry it)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
