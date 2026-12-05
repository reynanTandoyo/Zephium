# Protection report event wiring (T-473)

Owner: fork `reynanTandoyo/Zephium`.

## 1. Finding: why the Protection report stays at zero

A repo-wide search confirms that `ProtectionRecorder::record` and
`ProtectionRecorder::clear_page` are never called in production code:

- `crates/zephium-blocker/src/protection.rs:106-194`: defines
  `ProtectionRecorder`, `record(...)`, `clear_page(...)`, and `snapshot(...)`.
  The only call sites of `record` and `clear_page` are unit tests in the same
  file (`crates/zephium-blocker/src/protection.rs:268-319`).
- `desktop/src/lib.rs:3045-3090`: defines `PROTECTION_RECORDER: OnceLock<ProtectionRecorder>`
  and `blocker_protection_summary`, which only reads
  `protection_recorder().snapshot(site.as_deref())`. Nothing ever writes to
  `PROTECTION_RECORDER`.
- `crates/zephium-engine/src/platform/windows/content_filter.rs:300-338`: the
  Windows WebView2 `WebResourceRequested` callback calls
  `decide_observed_request(&args, callback_policy.as_ref(), &top_document)`
  (`line 317`), installs the blocked response (`line 329`), and calls
  `crate::platform::content_pause::record_installed_block(statistics.as_ref(), installed)`
  (`line 330`).
- `crates/zephium-engine/src/platform/content_pause.rs:93-102`:
  `record_installed_block` only increments `BlockedLoadCounter` (an atomic
  `u64` count in `crates/zephium-core/src/blocker/statistics.rs`).
- `crates/zephium-engine/src/host/blocker_statistics.rs:4-45` and
  `crates/zephium-app/src/shell/blocker_statistics.rs:33-120`: aggregate that
  atomic counter into daily totals (`BlockerStatsView`), which only carry
  counts—not domains, kinds, list names, or rules.
- `crates/zephium-blocker/src/cosmetics.rs`: builds static CSS stylesheets
  injected into the document; WebView2/WebKit apply CSS selectors natively
  without a per-element callback.

## 2. Where a block decision knows the event fields

- **Windows network blocks (`crates/zephium-engine/src/platform/windows/content_filter.rs:317-330`)**:
  - **Page site**: `top_document` holds the active top-level document URL, from
    which the page host is extracted.
  - **Blocked domain**: `args.Request().Uri()` (already extracted into
    `NetworkRequest` inside `decide_observed_request`) provides the request URL
    and host.
  - **Kind (`ad`, `tracker`, `script`, `element`)**: `NetworkRequest.resource_type`
    identifies `Script` directly (`BlockedKind::Script`); other blocked network
    resources (`Image`, `Fetch`, `XmlHttpRequest`, `Ping`, `Stylesheet`,
    `Media`, `Font`) can be classified as `Tracker` (e.g. `Ping`/`Fetch`/`XHR`
    or tracker list match) or `Ad` (default).
  - **List name and rule**: `NetworkRequestPolicy::decide(&NetworkRequest)`
    currently returns only `NetworkDecision` (`Allow` | `Block`), so the
    matched list name and rule are not surfaced yet. The underlying blocker
    engine (`adblock::Engine`) knows the matched rule, or a lightweight
    fallback label (e.g. `"built-in"`) can be used until the policy trait
    optionally returns match metadata.
- **Hidden elements (`BlockedKind::Element`)**: static cosmetic rules in
  `crates/zephium-blocker/src/cosmetics.rs` are applied by the browser engine
  as CSS; there is no per-element callback. Personal hide rules applied via the
  hiding picker are known at application time, if desired later.
- **macOS (`WKContentRuleList`)**: WebKit evaluates compiled content-blocker
  JSON natively and does not provide per-request domain/rule callbacks to Rust;
  macOS therefore cannot populate per-domain network items from WebKit.

## 3. Smallest change to feed `ProtectionRecorder`

Keep the engine edit minimal and fork-listed in `CLAUDE.md`:

1. **Sink hook in `crates/zephium-blocker/src/protection.rs`** (fork-owned):
   no change needed to `ProtectionRecorder` itself (or expose a small
   `Arc<ProtectionRecorder>` / callback sink).
2. **Pass an optional `Arc<ProtectionRecorder>` or callback into `EngineHost` /
   `ContentPause`** (minimal edits to upstream files):
   - `desktop/src/lib.rs`: pass `protection_recorder()` (or a closure calling
     `protection_recorder().record(...)`) when constructing the engine host,
     and call `protection_recorder().clear_page(&host)` on top-level
     navigation.
   - `crates/zephium-engine/src/platform/content_pause.rs`: store an optional
     block-event callback alongside `statistics: OnceCell<BlockedLoadCounter>`.
   - `crates/zephium-engine/src/platform/windows/content_filter.rs`: when
     `installed` is `true` at line 330, invoke the callback with
     `(page_host, request_host, kind, source_list, rule)` using the already
     extracted request/top-document strings (no extra COM calls, no
     allocations on the allow path, and strictly bounded/sanitized inside
     `ProtectionRecorder::record`).
3. **Private-window guard**: skip recording when the view belongs to a private
   partition so private browsing hosts never enter the volatile recorder.

Upstream files touched:

- `crates/zephium-engine/src/platform/content_pause.rs`
- `crates/zephium-engine/src/platform/windows/content_filter.rs`
- `desktop/src/lib.rs` (wiring the recorder into the engine and navigation hook)

## 4. Page-scoped vs. global state and `clear_page`

- **Global (session-scoped)**: `total_counts` (`total`, `ads`, `trackers`,
  `scripts`, `elements`) and `recent` (bounded ring of up to
  `MAX_RECENT_ITEMS = 64` items) persist across navigations for the browser
  session.
- **Page-scoped**: `sites[page_site]` (`page_counts` and `page_items`, bounded
  by `MAX_TRACKED_SITES = 32` and `MAX_ITEMS_PER_SITE = 128`) tracks what was
  blocked on the current visit to `page_site`.
- **When `clear_page` must run**: when a top-level document navigation commits
  (or starts a new load) for a non-private tab, call
  `protection_recorder().clear_page(&new_host)` so the page bucket reflects the
  current load rather than accumulating stale counts from earlier visits, while
  leaving `total_counts` and `recent` intact.

## 5. Test list

1. **Unit test (`crates/zephium-blocker/src/protection.rs`)**: `record`
   increments both `page_counts` and `total_counts`, sanitizes full URLs to
   domains only, caps `MAX_ITEMS_PER_SITE` / `MAX_RECENT_ITEMS`, and
   `clear_page` resets only the site bucket while preserving `total_counts`.
2. **Engine unit test (`crates/zephium-engine/src/platform/content_pause.rs`)**:
   block callback fires only when `installed == true`, never when paused or
   when `SetResponse` fails, and never for private partitions.
3. **Desktop IPC test (`desktop/src/lib.rs`)**: recording a block makes
   `blocker_protection_summary` return non-zero `total_counts`, `page_counts`,
   and matching `page_items` / `recent_items`; `clear_page` clears `page_items`
   while keeping `total_counts`.
4. **Native Windows hand check**: browse a site with known ads/trackers in
   Zephium Custom, open Settings > Privacy & security > Protection report,
   click Refresh, and confirm real counts and blocked domains appear.
