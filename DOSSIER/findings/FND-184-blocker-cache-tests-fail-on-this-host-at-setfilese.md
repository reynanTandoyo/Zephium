<!-- dossier-format: 1 -->
# FND-184 · Blocker cache tests fail on this host at SetFileSecurityW

- kind: finding
- status: approved
- created: 2026-12-14T23:00:09+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T23:00:09+01:00 by reynan
- valid-from: 2026-12-14T23:00:09+01:00
- topic: testing
- history: 2026-12-14T23:00:09+01:00 reynan via reynan-claude: created
- history: 2026-12-14T23:00:09+01:00 reynan via reynan-claude: approved

## Observation

On this Windows host 23 zephium-blocker tests (cache::tests windows_cache_*, webkit_*, worker::tests persistent cache) panic in the test helper at cache.rs:1940 where SetFileSecurityW sets the owner and protected DACL of a temp cache folder; the blocker source is identical to main, so this is a host/permission issue, not a fork regression

## Evidence

cargo test --locked -p zephium-blocker on fix/batch21 2026-12-14: 165 passed, 23 failed, all at cache.rs:1940; git diff main..HEAD -- crates/zephium-blocker touches only fuzz/Cargo.lock
