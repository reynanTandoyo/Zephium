<!-- dossier-format: 1 -->
# Values of ZEPH

## deny.chrono-exception-expiry

- value: 2026-12-31
- dimensionless: yes
- valid-from: 2026-11-26T23:35:40+01:00
- source: deny.toml (upstream c012ff567), upstream-merge-report.md
- note: RUSTSEC-2026-0543; zephium-calendar must move to jiff before (T-157)
- key: yes
- history: 2026-11-26T23:35:40+01:00 reynan via reynan-claude: set — 2026-12-31

## vault.windows-entry-max

- value: 2560
- unit: bytes
- valid-from: 2026-11-26T23:35:40+01:00
- source: CLAUDE.md fork table, OAuth row
- note: Windows Credential Manager blob limit per entry; OAuth records over 2 KiB are chunked
- history: 2026-11-26T23:35:40+01:00 reynan via reynan-claude: set — 2560 bytes

## frame.startup-request-budget

- value: 24
- unit: requests
- valid-from: 2026-11-26T23:35:40+01:00
- source: CLAUDE.md fork table, frame/vite.frame.ts row
- note: browser startup request budget the frame chunk groups must keep
- history: 2026-11-26T23:35:40+01:00 reynan via reynan-claude: set — 24 requests

## calendar.raw-ics-max

- value: 8
- unit: MiB
- valid-from: 2026-11-26T23:35:40+01:00
- source: CLAUDE.md fork table, Calendar cache row
- note: raw iCalendar text cap per stored resource
- history: 2026-11-26T23:35:40+01:00 reynan via reynan-claude: set — 8 MiB

## upstream.analysed-merge-target

- value: 9997ed745
- dimensionless: yes
- valid-from: 2026-11-26T23:35:41+01:00
- source: upstream-merge-report.md
- note: upstream/main analysed on 2026-11-25; upstream/main was a99a6411a on 2026-11-26
- key: yes
- history: 2026-11-26T23:35:41+01:00 reynan via reynan-claude: set — 9997ed745

## fork.profile-meta-version

- value: 32
- dimensionless: yes
- valid-from: 2026-11-26T23:35:41+01:00
- source: upstream-merge-report.md 3.1
- note: META user_version of the installed Zephium Custom and Dev profiles (assumed, ASM-001)
- history: 2026-11-26T23:35:41+01:00 reynan via reynan-claude: set — 32

## upstream.latest-checked

- value: a99a6411a
- dimensionless: yes
- valid-from: 2026-11-27T06:43:01+01:00
- source: git fetch upstream 2026-11-26; merge-tree check 2026-11-27
- note: upstream/main checked for conflicts; 26 conflicted files (25 from the report plus frame/src/domain/voice/settings.svelte.ts)
- key: yes
- history: 2026-11-27T06:43:01+01:00 reynan via reynan-claude: set — a99a6411a

