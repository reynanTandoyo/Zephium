# Optional Blocker Lists & Engine Capability Audit

Owner: fork `reynanTandoyo/Zephium` (`T-252`, `T-265`, `DEC-026`).

All optional blocking lists compile into Zephium's **single built-in blocker
engine** (`crates/zephium-blocker` + `crates/zephium-blocker-update` +
`crates/zephium-blocker-service`). No second blocker engine is added, no
uBlock Origin or AdGuard source code is copied, and optional lists are fetched
at runtime from their publishers rather than bundled into the installer.

## Built-in engine capability gaps (`crates/zephium-blocker`)

Audited against `crates/zephium-blocker/src/report.rs` (`InputDropReason`) and
`crates/zephium-blocker/src/compiler.rs`:

| Feature | Current engine status | Reason (`InputDropReason`) |
| --- | --- | --- |
| Network URL & domain rules | **Supported** | Compiled into runtime matcher & WebKit rules |
| Basic element hiding | **Limited** (fixed cosmetics only) | `UnsupportedCosmeticRule` in network-only policy |
| Procedural cosmetics (`:has()`, `:has-text()`, `:upward()`) | **Not supported** | `UnsupportedCosmeticRule` |
| Tracking-parameter stripping (`$removeparam`) | **Not supported** | `ForbiddenRemoveParam` |
| Response CSP injection (`$csp`) | **Not supported** | `ForbiddenCsp` |
| Redirect / noop resources (`$redirect`, `$redirect-rule`) | **Not supported** | `ForbiddenRedirect` |
| Generic cosmetic hiding overrides (`$generichide`) | **Not supported** | `ForbiddenGenericHide` |
| Tagged rules (`$tag`) | **Not supported** | `UnsupportedTag` |

When optional lists are compiled by the single engine, unsupported rule types
are safely dropped and accounted for in `CompilationReport` rather than
failing compilation.

## Optional runtime-fetched lists & licences

| Preference key | Category | Upstream publisher list (runtime HTTPS fetch) | Upstream licence |
| --- | --- | --- | --- |
| `blocker.list.annoyances` | Annoyances | Fanboy's Annoyance List (`easylist.to`) | CC BY-SA 3.0 / GPL-3.0 |
| `blocker.list.cookies` | Cookie notices | EasyList Cookie List (`easylist.to`) | CC BY-SA 3.0 / GPL-3.0 |
| `blocker.list.social` | Social widgets | Fanboy's Social Blocking List (`easylist.to`) | CC BY-SA 3.0 / GPL-3.0 |
| `blocker.list.malware` | Malware domains | Online Malicious URL Blocklist (`urlhaus.abuse.ch`) | CC0-1.0 |
| `blocker.list.adguard_extra` | AdGuard Tracking Protection | AdGuard Tracking Protection filter (`filters.adtidy.org`) | GPL-3.0 (data list only, fetched at runtime) |
| `blocker.list.ublock_extra` | uBlock Filters (Privacy) | uBlock Filters – Privacy (`ublockorigin.github.io`) | GPL-3.0 (data list only, fetched at runtime) |

### Licensing & packaging rules

1. Optional lists are **never** shipped inside the installer or committed as
   source files; users opt in via **Settings > Privacy & security** and the
   bounded updater downloads them directly from the publisher over HTTPS.
2. Only Zephium's own Rust/Svelte code is used; no third-party blocker code is
   copied.
3. Upstream list attributions and licences are recorded here and in
   `scripts/release/third_party_notices.py` when enabled.
