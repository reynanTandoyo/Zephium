<!-- dossier-format: 1 -->
# FND-126 · Fork change: Native print for privileged frames (T-740)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:25+01:00 by reynan
- valid-from: 2026-12-11T10:08:25+01:00
- task: T-740
- topic: upstream-sync
- history: 2026-12-11T10:08:25+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:25+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: fork-only desktop/src/frame_print.rs (frame_print command, MainOrMail) calls WebviewWindow::print, because PAGE_PRINT_DENY_SCRIPT locks window.print in privileged webviews. Upstream edits: desktop/src/lib.rs (mod frame_print and frame_print::frame_print in collect_commands). Frame: features/mail/lib/print.ts uses commands.framePrint. Regenerate bindings after a merge.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
