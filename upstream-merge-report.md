# Merging the official Zephium changes into the fork

> **Status (2026-11-25):** analysis only, nothing merged yet. Plan in `TODO.md`: milestone `T-141` (merge steps `T-142`..`T-157`), which waits for `T-054` (separate fork database track, `T-137`..`T-140`).
>
> **User decisions that override the recommendations below:**
> 1. **Database steps (3.1):** the user chose the *alternative* — the fork mail and calendar tables move into a fork-owned database file with its own version counter and a one-time conversion of existing profiles (`T-054`). Upstream META steps are taken unchanged; nothing is renumbered.
> 2. **Vault namespacing (3.2):** move the fork's Mail, Calendar and OAuth secrets once into the new per-identity area (`T-151`); AI keys and MCP secrets are entered again.
> 3. **Updater (`17079585a`):** accepted; matches the decision of no fork releases (`T-0004`).

Fork `main` dc16ebd50, official `upstream/main` 9997ed745 (2026-11-23), common ancestor 0a53d5c4e (2026-11-13).
The official repo has 246 new commits (190 real changes and 56 merge commits). The fork has 161 of its own.
Every check below was read-only (`git log/show/diff`, `git merge-tree --write-tree`). No repo file, branch or TODO entry was changed.

## In plain words

- **The merge is worth doing and is manageable.** Most official changes are fixes and hardening the fork wants: about 20 Windows fixes, 20 security and dependency fixes (including two RUSTSEC advisories), 30 browser-core fixes, 26 interface fixes and 63 Work/assistant fixes. There are two new features: a "mini window" for a single page and a custom website for new tabs. A third, a map/search engine, adds groundwork with nothing wired to the interface yet. The 20 macOS-only fixes are kept but cannot be checked on this PC.
- **There are no Zephium-account commits to bring in.** Some official commits edit test files and settings dialogs for the account the fork removed. Those parts are dropped, so the account stays deleted.
- **25 files conflict.** 13 are the language files (both sides added text at the end, so we keep both). 6 are account files the fork deleted (they stay deleted). 6 need real care, the most important being the startup code (`desktop/src/lib.rs`) and the database step list.
- **Three issues need a decision before the merge. They protect your data:**
  1. **Database numbering clash (critical).** The official code added its own database step 29 (it saves unsent Work drafts). The fork already uses 29 to 32 for Mail and Calendar, and your Zephium Custom profile is already at step 32. A careless merge would stop the app from opening that profile. Recommended fix: keep the fork's 29 to 32 unchanged and add the official step as 33. Each later official step goes after the fork's steps. This also completes task T-054.
  2. **Saved passwords will seem to disappear (critical for Mail/Calendar).** For safety, the official code now gives each app identity (such as Zephium Custom) its own private area in Windows Credential Manager. After the merge, Zephium Custom no longer sees the mail passwords, calendar passwords and Microsoft/Google sign-ins it saved before, and AI keys and MCP secrets disappear too. Recommended: a small one-time step that moves only the fork's own Mail, Calendar and sign-in entries into the new private area. AI keys and MCP secrets are shared with the installed official Zephium, so the fork must not take them. You enter those again once.
  3. **Automatic updates switch off for Zephium Custom.** The official code now only checks for updates in the official app. You already decided there will be no fork releases (T-0004), so the recommendation is to accept this.
- **Recommendation: do one full merge** (`git merge upstream/main` in a separate task branch and worktree), as CLAUDE.md requires. Cherry-picking 190 commits would hit many more conflicts (the official startup code was largely rewritten) and would make every later sync harder.
- **Before the first run of the merged app,** back up the profile folder (`%APPDATA%\app.zephium.custom`, and `%APPDATA%\app.zephium.dev` for the dev app). Database steps only go forward: once upgraded, the old Zephium Custom build refuses to open that profile.

## 1. Upstream commits by area

Counts are non-merge commits (190). The 56 merge commits add no content of their own. Six of them are PR merges (`#542`, `#548`, `#541`, `#562`, `#569`, `#576`) whose content is counted in their branch commits. Full list: `git log --oneline 0a53d5c4e..9997ed745`.

| Group | Count | Relevance to the fork |
| --- | --- | --- |
| Work / agentic / assistant | 63 | Used. Work mode and the assistant stay (with CLI models). One conflict (`page_assist/agent.rs`) |
| Browser core (engine, store, shell, notes, downloads, window, mini, map) | 30 | Used. Brings the new store migration (see 3.1) |
| Frame UI (settings, tabs, launcher, panel, new tab, import) | 26 | Used. Small conflicts in Sidebar, native events and budgets |
| Security, privacy, dependencies, blocker | 20 | Used. Two need fork decisions (vault namespace, updater) |
| Windows-specific | 19 | Used: the most valuable group for a Windows-only user |
| macOS-only | 19 | Not used. Kept as code, merges cleanly, cannot be verified here |
| CI, docs, release, test-only | 13 | Neutral. Hosted CI now checks every generated contract for drift |
| Account / Cloud | 0 own commits | 7 commits partly touch deleted account files: `57c244cf4`, `896cfc7fa`, `35c85b290`, `b574ea9d4`, `19c6915c3`, `3d11f2714`, `1606e7987`. Those hunks are dropped |
| Linux | 0 | none |

Notable commits:

- **Security/deps:** `ec481f132`/`0cf1c57a3`/`4d4742c8a` url 2.5.9 (RUSTSEC-2026-0592); `9997ed745` cookie 0.18.3 (RUSTSEC-2026-0594); `3d11f2714` Rust deps, 16 updates; `19c6915c3` JS deps, 41 updates; `5c94fa2f9` minimatch override; `e449bd223` picomatch exception; `c012ff567` + `c8c2bc485` chrono is unmaintained (RUSTSEC-2026-0543, deny exception expires 2026-12-31; zephium-app moved to jiff); `0d2bf70d1` **Windows vault entries scoped per build identity**; `17079585a` **updater only for `app.zephium`**; `31b67bf1a`/`04e0ebed9`/`c00d71b46` blocker scriptlet hardening, YouTube marker, seed refresh; `427f2c701`/`9a1f33826` favicon probes kept off proxies; `5d13ebb60`/`1a38ed807` trailing-dot host checks; `01b6111b5` private search terms filtered.
- **Windows:** `154866f95`/`633ab876d` restrict browser profile directory ACLs; `706e82ddd` reject unsupported passkey upgrades; `5410e8f63` tabs stay discardable; `eb1004746` private tabs can sleep; `4830ae8d6` no component updates in privileged WebView2; `0389a38c6` accent border hidden in fullscreen; `d68144890`/`169b4cfdc` extension toolbar button menu and profile behind a junction; `975f7061d`, `a956868bc`, `5097a97b4`, `30796cee9` Windows extension fixes; `468e6fc99` Windows shortcut labels in Notes.
- **Browser core:** `7d8d5a569`/`1b2d97f42` mini window (Windows and macOS); `5cf563fec` map engine plus anonymous public reader with proxy-aware `RouteSource` (groundwork only); `1606e7987` **unsent Work drafts survive relaunch (META v29)**; `26e266f72` drafts flushed on Windows shutdown; `65d46a81a`/`849bbb8ed` main window size/position restored; `80f323e5b` hidden tabs suspend after 5 minutes; `cc19db9ba` profile erasure also removes media/frames/connections/secrets; `bf16dbc9b`/`28a78062b` media blob durability; `df02ae664` long navigation URLs reported; `6578cf9e8`/`bfbf57dae` address-bar parsing; `acb4237e9` failed startup restores not repeated; notes robustness (`c786efcd4`, `d1c0d3298`, `720c34df4`, `7b477a177`).
- **Frame UI:** `2e95353e3` custom website for new tabs; `06fa9cef5` middle-click opens a tab; `57c244cf4` dialogs stay open when closing is vetoed; `52073028d`/`e91dd64f5` IME fixes; settings edit-preservation fixes (`d4c5f2940`, `815ebd8fb`, `361907b8f`, `43a0e177f`, `2838b5e30`, `7dcd872b7`); `19b0126fa`/`489cd2b5a` UI clocks and carets idle when hidden; `dcaf63c9f` panel startup requests bounded; `9ab3b9291`/`b02377e60` wallpaper fixes.
- **Work/assistant:** `d420c5ce6` stream timeout resets on progress (new `TimedOut` fault); `dcd449965` reply stops when the panel closes; `afdcac95f` asks before following off-site links; `11b3c86fa` confirm page actions with unknown effect; `59d2ba1cc` asks before storing durable memory; `cf7f99686` Windows drive paths in folder references; 40+ Work quality fixes (unreachable sites, currencies, sourcing, retries).
- **macOS-only (kept, unverified):** `de802b73b` launch on macOS 14, `f3cfebc37` keychain secret replacement, `e740b7b01` stalled background workers, `19408721c` end hung closed web processes, window-control fixes.

## 2. Conflicts (`git merge-tree --write-tree --name-only --messages main upstream/main`)

25 conflicted files. Merged tree object (for inspection): 997e10ed7c53.

| File(s) | Why | Resolution |
| --- | --- | --- |
| `crates/zephium-account/Cargo.toml` (modify/delete) | Fork deleted the crate; upstream bumped a dep | `git rm`. Workspace is `crates/*`, so leaving it breaks every cargo command |
| `frame/src/app/browser/tests/NewTabAccountLook.component.test.ts`, `frame/src/features/settings/tests/Account{Avatar,Billing,Page,PageLook}.component.test.ts` (modify/delete) | Fork removed the account UI | `git rm` all five |
| `crates/zephium-store/src/migrations.rs` (2 hunks) | Fork META v29-v32 (mail, calendar, calendar OAuth, calendar indexes) vs upstream META v29 `work_composer_drafts`; plus the pinned fingerprint list | Keep fork v29-v32 unchanged; add upstream's migration as **version 33** with a comment `upstream META v29 (1606e7987)`; keep fork fingerprints 29-32 and add `(33, <computed>)` from `print_schema_fingerprints`. See 3.1 |
| `crates/zephium-work-composition/src/page_assist/agent.rs` | Fork removed the `hosted` flag (Cloud); upstream split `call` into `call_limited` with idle/overall timeouts and a `TimedOut` fault | Take upstream's structure, drop the `hosted` parameter from `call`, `call_limited`, `call_for_test` and their callers, keep `fault::model_fault(error)` single-argument |
| `desktop/src/lib.rs` (2 large hunks) | Upstream rewrote `run()` setup into stages (+2258/-1244 lines); fork made a ~145-line diff | Take upstream's file (`git checkout --theirs`), then re-apply the fork diff by hand. That diff covers: drop `mod account` and the account commands, events, menu entries and `settings.account`; add `mod legacy_vault/ai_apps/calendar/mail/oauth`; add the ai_apps, calendar, mail, oauth and `focus_alerts::mail_notify_new` commands and the `CalendarChanged`, `MailChanged`, `MailComposeRequested` events; add `SeedDefaultEssentials` in `tabs_bootstrap`; add the mode.mail/mode.calendar menu and pages; add `calendar::install` and `mail::install` and replace `account::install` with `legacy_vault::drop_account_items`; add the mailto hook in the engine event sink. Keep upstream's `zephium_credentials::set_windows_identity` call |
| `frame/messages/*.json` (13 files) | Both sides appended keys at the end (fork 492, upstream 28; only overlap is the trailing comma of `tab_switcher_all`) | Keep both blocks, fix commas; no key collisions |
| `frame/bundle-budgets.json` (6 hunks) | Upstream updated account chunk entries and sizes | Drop the account entries (`features/account/*`, `settings/components/account/*`, `AccountPage.svelte`, `SettingsIdentity.svelte`); then re-record with `pnpm --dir frame run budgets` and explain each change |
| `frame/src/features/sidebar/components/Sidebar.svelte` | Fork `inMode` (all modes) vs upstream `!fullColumnShown() && (inWork ...)` | `railed = !fullColumnShown() && (inMode || (browserPage.toolPage() && !isHidden()))`, `compact` from upstream |
| `frame/src/shared/ipc/native-events.ts` | Import list: fork `MailChanged`, `MailComposeRequested` vs upstream `MiniView` | Keep all three |

**These need fixes but do not show as conflicts.** They merge cleanly as text but then fail to build or test:

- New upstream `frame/src/features/settings/tests/DialogHost.svelte`, `AccountDialog.component.test.ts`, `dialog-cancel.test.ts` import `../components/account/AccountDialog.svelte`. The fork renamed it to `SettingsDialog.svelte` (git followed the rename and the upstream Escape fix merged into it). Retarget them to `SettingsDialog.svelte` and rename the test to `SettingsDialog.component.test.ts`.
- New upstream `frame/src/app/browser/tests/SettingsSearchScroll.component.test.ts` imports `$shared/testing/account` and mocks `accountGet`. Remove the account fixture and mock.
- `frame/src/shared/ipc/bindings.ts` auto-merged as text. Regenerate it (`cargo test -p zephium-desktop --locked export_typescript_bindings`) and review `work-constants.ts` and `theme-presets.json`, which upstream CI now checks too (`6cbefedfa`).
- `Cargo.lock` auto-merged without markers, `pnpm-lock.yaml` comes from upstream unchanged (fork never touched it). Check with `cargo check --locked` and `pnpm install --frozen-lockfile`. If `--locked` refuses, regenerate the lock minimally and review the diff.
- `frame/vite.frame.ts` auto-merged: the fork's `browser-controls`/`browser-downloads` chunk groups now sit next to upstream's new `ui-core`/`chrome-shared` patterns and `mini.html`. Re-run the frame build and startup request-budget tests.
- `desktop/src/updates.rs` (upstream `17079585a`): the updater now runs only for `app.zephium`, so Zephium Custom shows updates as unsupported. Accept (matches T-0004).

## 3. Critical risks

### 3.1 META migration collision (critical)

The runner (`migrations::apply` / `validate_current`) trusts `PRAGMA user_version` and then compares the **exact** schema with the one rebuilt from the migration list. Upstream's v29 creates `work_composer_drafts`. The fork's v29 creates the mail tables, and installed Zephium Custom and Zephium Dev profiles are already at fork v32.

- If upstream v29 is put first and the fork renumbered to 30-33, a v32 profile fails validation ("sqlite_schema does not match the claimed migration version") and the store refuses to open at startup.
- **Recommended scheme ("fork first, upstream appended"):** never renumber a shipped fork step. Each new upstream META step is appended after the last fork step under the next free number (now: upstream v29 becomes fork v33). Write the mapping into CLAUDE.md. Zephium Custom and Dev never open an official profile, so the numbers do not need to match the official app. Upstream code only addresses META by `META.len() - 1` or by indexes at or below 22, so nothing else changes.
- This meets T-054's acceptance (documented scheme plus a test upgrading a v32 fork DB after an upstream migration was added). The migration child **replaces T-054**: close T-054 when it is done.
- Alternative (larger, for later if wanted): move the mail/calendar tables into a fork-owned database file with its own version counter and a one-time copy. That avoids future renumbering but touches hub/actor plumbing.
- Upgrades are forward-only: once a profile is at v33, the old v32 build refuses it ("newer than supported"). Back up the profile first.

### 3.2 Windows Credential Manager namespacing (critical for user data)

`0d2bf70d1` adds `isolated_identity`: `app.zephium` and `app.zephium.dev` keep plain target names, and every other identifier (including `app.zephium.custom`) uses `app.zephium-build/<hex id>/app.zephium.…`. Zephium Custom then no longer finds:

- the fork's own secrets: `app.zephium.mail|<id>`, `app.zephium.calendar|<id>`, `app.zephium.oauth|<id>` and its chunk entries
- the shared AI provider keys and MCP secrets

Today Zephium Custom shares plain names with the installed official Zephium, which is the problem upstream fixed. Recommended: a fork-owned one-time carry-over of only the three fork prefixes into the namespace, for `app.zephium.custom` only. AI keys and MCP secrets are entered again and never copied from the shared area. Also, `desktop/src/legacy_vault.rs` becomes a no-op under the namespace. For the dev identity it can only delete the official app's `app.zephium.account` sign-in, so remove it.

### 3.3 Other risks

- `desktop/src/lib.rs` is the riskiest hand resolution. Missing a fork command breaks Mail, Calendar or OAuth IPC silently until bindings regeneration or `pnpm --dir frame run check` shows it.
- `zephium-calendar` uses chrono directly. The deny exception for RUSTSEC-2026-0543 expires 2026-12-31. Follow-up: move it to jiff.
- Mail remote images and calendar HTTP use the fork's own public-only resolvers. Upstream's new proxy-aware `RouteSource` does not cover them (behaviour unchanged; idea only).
- Known baseline failures (not caused by the merge): 10 zephium-app Windows tests, T-067 component tests (NewTabLook, NewTabCustomization, Tasks) and T-068 timeouts under load.
- macOS changes cannot be verified on this machine.

## 4. Recommendation

Do a full merge of `upstream/main` (9997ed745) in a new worktree `C:\Project\Zephium-merge` on branch `merge/upstream-2026-11-23`, with `--no-commit`. Resolve the conflicts as in section 2, apply the migration scheme from 3.1 inside the merge, regenerate the generated files, then commit the merge. Do the vault carry-over, CLAUDE.md update and quality gates as follow-up commits on the same branch. Push or open a PR to `origin` only with the user's approval (never to `upstream`). Finish this before the release build that the paused batch (T-049 and the review round) is heading for. The merge does not touch the mail/calendar files under review.

Child tasks: `T-141` in `TODO.md` (`todo show T-141`).
