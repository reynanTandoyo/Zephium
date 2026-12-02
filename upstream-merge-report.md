# Merging the official Zephium changes into the fork

> **Status (2026-12-02):** merged on branch `merge/upstream-be3534a48` (worktree `C:\Project\Zephium-merge`); not yet on fork `main`. The one conflict was resolved as planned (account `Cargo.toml` removed). A second, unplanned fix: upstream pinned `zeroize =1.9.2` and the fork crates `zephium-calendar`, `zephium-mail`, `zephium-oauth` and `desktop` pinned `=1.9.1`, so cargo could not resolve; the four pins now read `=1.9.2` and `Cargo.lock` needed no change. IPC bindings regenerated: no drift. Bundle budgets unchanged. Plan in `TODO.md`: milestone "Merge the official Zephium changes up to be3534a48". The previous merge (`a99a6411a`, milestone `T-141`) is on fork `main` and on GitHub.
>
> **User decisions in force** (dossier): DEC-006 fork Mail and Calendar tables live in `fork.sqlite` with their own `FORK_META` list, upstream `META` is taken unchanged; DEC-007 fork vault secrets copied once into the per-identity area; DEC-009 the Zephium account and hosted Zephium AI stay deleted; DEC-002 no fork releases (the updater stays off for `app.zephium.custom`); DEC-013 fork changes stay in fork-owned files.

Fork `main` `b07bd8a76`, official `upstream/main` `be3534a48` (2026-12-01, still tag `v1.0.5`), common ancestor `a99a6411a` (the last merge).
The official repo has **80 new commits: 67 changes and 13 merge commits**, 125 files, about +14,000 / -1,300 lines. Every check below was read-only (`git log`, `git diff`, `git merge-tree --write-tree --name-only --messages main upstream/main`).

## In plain words

- **Easy merge.** Only one file conflicts, and it is the deleted account crate, which stays deleted.
- **Half of it is new groundwork nobody sees yet:** a "search map" engine that reads a website's structure (map, map-driver, xtask bench). Not wired to the interface.
- **Useful for us:** fixes for typing with an input method (Escape no longer cancels text being composed) in sidebar fields, bookmarks, tasks and shortcut recording; Alt+D focuses the address bar; downloads and settings fixes; Windows proxy detection for Work fetches; 39 dependency updates including a security pin (`cross-spawn` 7.1.0, GHSA-ghv9-86vm-4v8m).
- **A new CI check rejects AI attribution lines** in pull requests. The fork's commits carry none (AGENTS.md rule), so nothing changes for us.
- **No database step**: upstream `META` is unchanged, so the fork database track (DEC-006) is not touched.

## 1. Upstream commits by area

| Group | Non-merge commits | Relevance to the fork |
| --- | --- | --- |
| Search map engine (`zephium-map`, `zephium-map-driver`, `xtask` bench, architecture doc) | 32 | Groundwork, no interface. Kept as is. |
| Fetch / proxy (anonymous public reader, one address guard, Windows proxy via WinHTTP, auto-detect refused unless proven off, macOS per-domain proxy refusal) | 8 | Used by Work. The fork's own fetchers (mail remote images `PublicHttps`, calendar `http.rs`) are separate and unchanged; reusing the new upstream reader is an idea, not part of this merge. |
| Work / agentic (page lane release after a refusal, provider helper gating, redirect limit) | 6 | Used. |
| Frame UI: IME Escape in sidebar fields (`842f3edc3`), bookmarks (`2fdef3732`), task titles (`8949dbf54`), shortcut recording (`6b6e5fccc`); Alt+D focuses the address bar (`d281c5dfe`, `a919dd386`, `33786ac5a`); onboarding Import wording and the Ask the page shortcut (`3462ea13b`); downloads (`d45db149c`, `40f76a340`); wallpaper save report (`f92f4a5a4`) | 11 | Used. Adds `isComposing` in `frame/src/shared/lib/keyboard`, which the fork's Mail and Calendar fields could use too (follow-up task). |
| Dependencies and lockfiles: Rust group (6, `a97063892`), JavaScript group (33, `fd3ac4e3a`), `cross-spawn` 7.1.0 security pin (`a433473cc`), blocker fuzz lockfile (`69d2c3b7f`) | 4 | Used. `Cargo.lock` and `pnpm-lock.yaml` merge without markers; check with `--locked` / `--frozen-lockfile`. |
| CI: attribution check for PRs (`907de5f01`, `a7eca39e1`, `4bf1e228a`), actions bump (`b5cc581ab`) | 4 | Neutral for the fork (no AI attribution in fork commits; fork work is pushed to `main`, not via PRs). |
| macOS (HTTP loads in web content, `6a96cee01`) and a desktop test (`f18044399`) | 2 | Kept, cannot be verified on this PC (DEC-003). |

Full list: `git log --oneline --no-merges a99a6411a..be3534a48`.

## 2. Conflicts

| File | Why | Resolution |
| --- | --- | --- |
| `crates/zephium-account/Cargo.toml` (modify/delete) | The fork deleted the account crate (DEC-009); upstream bumped a dependency in it | `git rm` it. The workspace is `crates/*`, so leaving it breaks every cargo command. |

**Merge cleanly but need a check:**

- `frame/src/features/sidebar/components/Sidebar.svelte`: upstream switches to `isComposing(event)`; the fork's `inMode` rail logic must survive (it merges cleanly).
- `frame/src/features/onboarding/components/steps/Import.svelte` and `Launcher.svelte` (+ tests): upstream wording changes; the fork's planned password-manager setup step (`T-175` children) is added after Essentials and must be built on top of the merged files.
- `desktop/src/lib.rs`: upstream adds `shell_command_id` (alternate shortcuts run as their canonical command) and a macOS plist test; the fork's `mode.mail` / `mode.calendar` commands must still run.
- `frame/messages/*.json` (13 files) merge without markers; regenerate i18n and run the frame check.
- `frame/src/shared/ipc/bindings.ts`: regenerate with `cargo test -p zephium-desktop --locked export_typescript_bindings` and check there is no drift.
- `frame/bundle-budgets.json` is not touched by upstream, but the 33 JavaScript updates may change sizes: rebuild and explain any change.

## 3. Risks

- **Known environment-only failures on this PC** (dossier FND-027): zephium-blocker cache tests in the `C:\Project\Zephium` checkout, the zephium-private-fs symlink test (Os 1314), a flaky SemanticMedia component test. They are not merge failures.
- **Build in the worktree's own target folder** (LES-005, FND-024): a shared cargo target can run another worktree's code.
- **Pending fork work that touches the same areas** (sidebar mode switch T-170/T-171, onboarding T-169 and the password-manager step): do this merge first, so those tasks start from the merged files.
- macOS changes cannot be verified here (ASM-005).

## 4. Recommendation

One full merge of `be3534a48` (or newer after a fresh `git fetch upstream`) in its own worktree and branch, as the previous merges (DEC-014): `git rm` the account `Cargo.toml`, regenerate bindings and i18n, check budgets, run the full checks with the worktree's own target folder, then merge into fork `main` and push only with the user's yes. Never push to `upstream`.
