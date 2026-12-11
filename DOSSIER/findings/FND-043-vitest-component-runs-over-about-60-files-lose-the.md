<!-- dossier-format: 1 -->
# FND-043 · Vitest component runs over about 60 files lose the Chromium connection on this W

- kind: finding
- status: approved
- created: 2026-12-11T07:53:34+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T07:53:34+01:00 by reynan
- valid-from: 2026-12-11T07:53:34+01:00
- task: T-712
- topic: testing
- history: 2026-12-11T07:53:34+01:00 reynan via reynan-claude: created
- history: 2026-12-11T07:53:34+01:00 reynan via reynan-claude: approved

## Observation

Vitest component runs over about 60 files lose the Chromium connection on this Windows machine ("Browser connection was closed"); the files left over never run, so the count of passed files is short of the total

## Evidence

src/features/mail+settings in one run: 69 of 99 files ran, a different file failed to start each time; the same folders run separately: mail 33/33, settings 66/66
