<!-- dossier-format: 1 -->
# LES-026 · A todo verify line is one runnable command that todo runs in PowerShell: prose s

- kind: lesson
- status: approved
- created: 2026-12-17T09:33:58+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-1014
- topic: process
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-17T09:33:58+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

A todo verify line is one runnable command that todo runs in PowerShell: prose such as 'node check from the last step' or bash/JS backtick quoting fails at the deferred TEST checks. Write verify lines as real PowerShell commands, and give engine clippy the agentic-browser feature as CI does, or old dead code (T-209) fails it.

## Valid for

Planning todo tasks in this repo with todo 1.6 on Windows; verify lines run deferred by phase run test

## Evidence

Batch 27 TEST run 1 (2026-12-17): T-1015/T-1021 verify ran 'node check' (module not found), T-1130 engine clippy without the feature failed on agent_screenshot_buffer.rs/work_website_data.rs; fixed with todo set --verify, todo verify passed
