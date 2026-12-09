<!-- dossier-format: 1 -->
# HOW-001 · Build the Zephium Custom installer

- kind: howto
- status: approved
- created: 2026-11-26T23:36:12+01:00
- author: reynan
- via: reynan-claude
- software: Zephium Custom
- topic: build-release
- tags: installer,build,identity
- related: DEC-001
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:36:12+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-001
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Purpose

Produce the fork installer without touching the installed official Zephium.

## Steps

1. From the repository root run cmd /c pnpm build:custom in the background (long build). 2. The installer is target\release\bundle\nsis\Zephium Custom_<version>_x64-setup.exe. 3. The release app uses the profile %APPDATA%\app.zephium.custom.

## Traps

Never run plain pnpm build: it builds the official identity app.zephium, overwrites the installed Zephium and its profile and pulls official updates. Never launch or read %LOCALAPPDATA%\Zephium. Back up the profile before running a build with new database steps: steps only go forward.

## Tested with

Zephium Custom 1.0.5 on Windows 11 (T-0001, 2026-11-13)
