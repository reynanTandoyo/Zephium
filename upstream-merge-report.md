# Merging the official Zephium changes into the fork

> **Status (2026-11-27):** merge of `upstream/main` at `a99a6411a` in progress on branch `reynanTandoyo/w14-upstream` (milestone `T-141`, steps `T-142`..`T-157`). `T-054` (separate fork database track) landed on fork `main` before this merge, so `crates/zephium-store/src/migrations.rs` no longer conflicts.
>
> **User decisions in force:**
> 1. **Database steps (DEC-006):** fork Mail and Calendar tables live in `fork.sqlite` (`FORK_META` v1–v5). Upstream `META` (now v29, `work_composer_drafts`) is taken unchanged; nothing is renumbered.
> 2. **Vault namespacing (DEC-007):** move only the fork's Mail, Calendar and OAuth secrets (`app.zephium.mail|`, `app.zephium.calendar|`, `app.zephium.oauth|` and chunk entries) once into the new per-identity area for `app.zephium.custom` (`T-151`). AI keys and MCP secrets are re-entered; `legacy_vault.rs` is removed (`T-152`).
> 3. **Updater (`17079585a`):** accepted; updater runs only for `app.zephium`, matching T-0004 (no fork releases).
> 4. **Account removal (DEC-009):** Zephium account and hosted Zephium AI stay deleted; deprecated serde variants remain for deserializing old saved runs.

Fork `main` `228964b20`, official `upstream/main` `a99a6411a` (tags up to `v1.0.5`), common ancestor `0a53d5c4e` (2026-11-13).
The official repo has 261 new commits (203 non-merge changes and 58 merge commits) — 15 commits beyond the previously analysed `9997ed745`. The fork has 217 non-merge commits of its own since `0a53d5c4e`.

## 1. Upstream commits by area

Non-merge commits since `0a53d5c4e` total 203 (190 up to `9997ed745` plus 13 non-merge and 2 merge commits in `9997ed745..a99a6411a`). Full list: `git log --oneline 0a53d5c4e..a99a6411a`.

| Group | Relevance to the fork |
| --- | --- |
| Work / agentic / assistant | Used. Work mode and the assistant stay (with CLI models). One conflict (`page_assist/agent.rs`). |
| Browser core (engine, store, shell, notes, downloads, window, mini, map) | Used. Brings `META` v29 (`work_composer_drafts`), mini window, map engine groundwork, and split/drag fixes. |
| Frame UI (settings, tabs, launcher, panel, new tab, import, voice) | Used. Conflicts in `Sidebar.svelte`, `native-events.ts`, `voice/settings.svelte.ts`, `Tasks.component.test.ts`, `bundle-budgets.json`, and `messages/*.json`. |
| Security, privacy, dependencies, blocker | Used. Includes RUSTSEC `url` 2.5.9 / `cookie` 0.18.3, `dirs` 7.0.0, `rfd` 0.18.0, `zeroize` 1.9.1, `libc` 0.2.191, Windows vault namespacing (`0d2bf70d1`), and `app.zephium`-only updater (`17079585a`). |
| Windows-specific | Used: profile directory ACLs, passkey checks, tab sleeping/discarding, extension toolbar menu, fullscreen accent border, IME/drag fixes. |
| macOS-only | Kept as code, merges cleanly, cannot be verified on this Windows machine. |
| CI, docs, release, test-only | Neutral. Hosted CI checks `bindings.ts`, `work-constants.ts`, and `theme-presets.json` for drift. |
| Account / Cloud | Hunks touching deleted account files are dropped; account stays deleted. |
| Linux | None (unsupported). |

Notable commits in `9997ed745..a99a6411a` (beyond the `9997ed745` baseline):
- `a99a6411a` fix(tabs): leave IME Escape to the input method
- `4581967d2` fix(tabs): keep a drag owned by its starting pointer
- `d10ab2457` / `73938d294` build(deps): bump `dirs` 7.0.0 and `rfd` 0.18.0
- `f9503f92f` fix(search): reset launcher on profile change or unedited address dismissal
- `f291362b2` fix(voice): release settings listeners on failure or restart
- `fb62b38a2` fix(spaces): clear interrupted reorder gestures
- `053364d40` fix(tabs): move detached split tabs to the drop position
- `6b5ee445b` fix(ui): rename tab menu Reload Tab to Refresh
- `ab54f2bb5` fix(downloads): hide the ETA once the byte total is reached
- `a0c7f0154` fix(mini): release startup listeners when the window closes
- `5d1a60b78` fix(settings): pause new tab URL edits during reset
- `be9abc80d` fix(ui): settle sidebar and split drag gestures

## 2. Conflicts (26 files)

`git merge --no-ff --no-commit a99a6411a` produced 26 unmerged paths:

| File(s) | Why | Resolution |
| --- | --- | --- |
| `crates/zephium-account/Cargo.toml` (modify/delete) | Fork deleted the crate; upstream bumped a dep | `git rm`. Workspace is `crates/*`, so leaving it breaks cargo. |
| `frame/src/app/browser/tests/NewTabAccountLook.component.test.ts`, `frame/src/features/settings/tests/Account{Avatar,Billing,Page,PageLook}.component.test.ts` (modify/delete, 5 files) | Fork removed the account UI | `git rm` all five. |
| `crates/zephium-work-composition/src/page_assist/agent.rs` | Fork removed `hosted` (Cloud); upstream added `call_limited` timeouts and `TimedOut` fault | Took upstream's `call_limited` / `TimedOut` structure, removed `hosted` parameter from `call`, `call_limited`, `call_for_test`, and kept single-arg `fault::model_fault(error)`. |
| `desktop/src/lib.rs` | Upstream rewrote `run()` setup into stages (+2258/-1244 lines); fork adds Mail, Calendar, OAuth, AI apps, modes, essentials, toast/mailto hooks, and drops account | Checked out upstream (`--theirs`), dropped `mod account`, `account::*` commands/events, `settings.account`, and Account menu item; re-applied all fork modules, commands, events, `SeedDefaultEssentials`, `mode.mail`/`mode.calendar`, `focus_alerts::install`, `calendar::install`, `mail::install`, `legacy_vault::drop_account_items`, and `mailto` sink hook; kept upstream `set_windows_identity`. |
| `frame/messages/*.json` (13 files) | Both sides appended keys at the end | Kept both fork keys and upstream keys, fixed trailing commas, verified valid JSON with `pnpm --dir frame run i18n`. |
| `frame/bundle-budgets.json` | Upstream updated account chunk entries and sizes | Dropped account entries (`features/account/*`, `settings/components/account/*`, `AccountPage.svelte`, `SettingsIdentity.svelte`) and re-recorded budgets with `pnpm --dir frame run budgets`. |
| `frame/src/domain/voice/settings.svelte.ts` | Fork `6b70e035e` removed Zephium AI voice options; upstream `f291362b2` releases settings listeners on failure/restart | Kept upstream's `listenAll` + `generation` + `try/catch` listener fix without `events.accountChanged.listen(refresh)`. |
| `frame/src/features/sidebar/components/Sidebar.svelte` | Fork uses `inMode` (all modes); upstream added `!fullColumnShown()` | Combined as `railed = !fullColumnShown() && (inMode || (browserPage.toolPage() && !isHidden()))` and `compact = !fullColumnShown() && (railed || tool !== null || isCompact())`. |
| `frame/src/features/tasks/tests/Tasks.component.test.ts` | Fork T-067 added `await expect.element(title).toBeVisible()`; upstream added `.detail-save` poll | Kept both assertions. |
| `frame/src/shared/ipc/native-events.ts` | Fork added `MailChanged`, `MailComposeRequested`, `MailShowInbox`; upstream added `MiniView` | Kept all four imports. |

**Clean merges that still required fixes:**
- `crates/zephium-store/src/migrations.rs` merged cleanly because `T-054` already moved fork tables to `fork.sqlite` (`FORK_META`). Updated `fork_migrations.rs` test `upstream_meta_v29_is_not_touched_and_opens_normally` to build a real `META` v29 DB and verify it opens normally.
- `frame/src/features/settings/tests/DialogHost.svelte`, `AccountDialog.component.test.ts` (renamed to `SettingsDialog.component.test.ts`), and `dialog-cancel.test.ts` imported `../components/account/AccountDialog.svelte`; retargeted to `../components/SettingsDialog.svelte`.
- `frame/src/app/browser/tests/SettingsSearchScroll.component.test.ts` imported `$shared/testing/account` and mocked `accountGet`; removed both.
- `crates/zephium-cli-models/Cargo.toml` (`libc` `0.2.186` -> `0.2.191`) and `crates/{zephium-calendar,zephium-mail,zephium-oauth}/Cargo.toml` + `desktop/Cargo.toml` (`zeroize` `1.9.0` -> `1.9.1`) aligned with upstream's exact pins; `Cargo.lock` updated minimally for `quick-xml` (`0.41.0` for `zephium-calendar`/`zephium-mail`, `0.42.0` for upstream crates).
- Regenerated `frame/src/shared/ipc/bindings.ts`, `work-constants.ts`, `theme-presets.json`, `frame/src/shared/i18n`, and `frame/bundle-budgets.json`.

## 3. Critical risks & follow-ups

1. **Windows Credential Manager namespacing (`T-151` / `T-152`):** `0d2bf70d1` namespaces `app.zephium.custom` targets under `app.zephium-build/<hex id>/...`. Follow-up `T-151` moves only `app.zephium.mail|`, `app.zephium.calendar|`, and `app.zephium.oauth|` once; `T-152` removes `legacy_vault.rs`.
2. **`chrono` deprecation (`T-157`):** `deny.toml` expires RUSTSEC-2026-0543 on 2026-12-31; `T-157` moves `zephium-calendar` to `jiff`.
3. **Database forward-only upgrade:** back up `%APPDATA%\app.zephium.custom` and `%APPDATA%\app.zephium.dev` before running the merged build (`META` advances to v29).
4. **Known baseline failures (FND-003):** 10 `zephium-app` Windows tests, T-067 component tests, and T-068 parallel timeouts. macOS changes cannot be verified on Windows.
