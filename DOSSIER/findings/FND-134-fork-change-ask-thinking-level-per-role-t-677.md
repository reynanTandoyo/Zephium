<!-- dossier-format: 1 -->
# FND-134 · Fork change: Ask thinking level per role (T-677)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-677
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork changed: preference work.models.<profile>.page.effort; work_set_model_effort takes a WorkModelRole and WorkModelsV1 gains page_effort (crates/zephium-app/src/work_models.rs, desktop/src/work_models.rs, desktop/src/page_assist.rs); zephium-work-composition page_assist no longer clamps to the sidebar effort; frame ModelPicker shows the role's level. Regenerate bindings after a merge.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
