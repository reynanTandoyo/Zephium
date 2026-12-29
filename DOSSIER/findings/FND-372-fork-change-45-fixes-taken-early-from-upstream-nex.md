<!-- dossier-format: 1 -->
# FND-372 · Fork change: 45 fixes taken early from upstream/next (T-1472, 2026-12-29)

- kind: finding
- status: approved
- created: 2026-12-29T03:48:39+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T03:48:39+01:00 by reynan
- valid-from: 2026-12-29T03:48:39+01:00
- task: T-1472
- topic: upstream-sync
- history: 2026-12-29T03:48:39+01:00 reynan via reynan-claude: created
- history: 2026-12-29T03:48:39+01:00 reynan via reynan-claude: approved

## Observation

Taken with git apply --3way from upstream/next (2.0) at 77741dbd7, so a later merge of 2.0 finds the same lines already there: take the upstream side unless named here. Downloads (download_files_windows.rs, downloads.rs, downloads/platform_windows.rs, core downloads.rs): 71a8565c4 f31c1ae40 8076cd4a8 8f79ffb68, and with T-1490 cba6fcada dafbcc53e; the restart counter sits on the native handle and starts afresh when the fork's download booster gives a download back. Address bar and small ones: c14ed8945 51631a593 2792cba11 303b7c818 85c321eeb bf0a451db c69538521 d66d29f3e e72accf5e ad2dc0c1c. Proxy question: only a part of ca9b252b0; the fork has one app-wide proxy, so native_challenge gets that proxy instead of the profile (T-1497). Blocker: f9c2a7647 e5d873b80 def5ce8fd a38015115 288b35cfb (without its docs), vendor/adblock 8e531391f. Tabs, extensions, media: aa7dfbca1 6c6a1962f d761c3568 913566731 224fb851c 988b357b9 85f83b34b (Spotify watch kept, tests of upstream #1023 left out). d7316cd99: script builtin ID is 14, not 8 (8 is the fork's passkey guard), a call with window id -1 is refused, popouts (T-796) and the passkey guard (T-780) unchanged. Import: 77eb9e1eb 59b57294c b81f5197b 1de3cd390 8a5a0d525 0bd9ce368 511c946fc (fork's URL check kept; sealed bookmarks still use the Busy text). Notes, assist, store, Work: 169c79fc2 c88e4aefd 13f0f07aa 6172b2373 f97440d3a 9f4e08c57 ae9849203 8ada3b2b3 21b72a9ec (without product_prefix), contains_value of 3ef544950. AI: only the request form of 3d5fa5a23 (tool_choice auto for newer Claude models), not its model list (DEC-130).

## Evidence

git diff 7009fab76..HEAD (cycle of 2026-12-29)
