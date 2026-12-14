<!-- dossier-format: 1 -->
# FND-180 · Zephium's UI thread needs more than the 1 MiB Windows default stack

- kind: finding
- status: approved
- created: 2026-12-14T04:46:30+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T04:46:30+01:00 by reynan
- valid-from: 2026-12-14T04:46:30+01:00
- task: T-938
- topic: build-release
- history: 2026-12-14T04:46:30+01:00 reynan via reynan-claude: created
- history: 2026-12-14T04:46:30+01:00 reynan via reynan-claude: approved

## Observation

Opening Ask Zephium crashed the installed build every time with a main-thread stack overflow. Not endless recursion: the same exe with an 8 MiB stack reserve worked. desktop/build.rs now links the Windows binary with /STACK:8388608 (upstream file, one line) and a desktop test checks the PE header. To find a stack overflow's thread on Windows, start zephium-desktop.exe with stderr redirected: Rust prints the thread name.

## Evidence

Live QA 2026-12-14, build 31fe449a7: crash 0xc00000fd at __chkstk, stderr thread 'main' has overflowed its stack; PE-patched copy with 8 MiB opened Ask Zephium fine
