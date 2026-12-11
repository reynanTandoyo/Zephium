<!-- dossier-format: 1 -->
# FND-057 · Fork change: AI apps as model backends (T-0008, design docs/fork-cli-models.md)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0008
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: AI apps as model backends (T-0008, design `docs/fork-cli-models.md`)

new `crates/zephium-cli-models`, `crates/zephium-app/src/work_models_cli.rs`, `desktop/src/ai_apps.rs`, `frame/src/domain/ai/apps.svelte.ts`, `frame/src/shared/ui/AiAppRow/`; small edits in core `work/model.rs` (providers `claude_code`/`antigravity`/`open_code`, wire `cli`), agentic `lead/*`, app `work_models.rs`, desktop `work_models.rs`/`lib.rs`, frame AI settings/picker/onboarding; onboarding JS budget raised for the new option

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
