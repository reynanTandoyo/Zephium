# DuckDuckGo autoconsent

- Package: `@duckduckgo/autoconsent` 19.6.0
- Source: <https://github.com/duckduckgo/autoconsent>
- Commit: `43064e57b3d4b37c7c22db16808b7157bc72ac2e`
- Archive: <https://registry.npmjs.org/@duckduckgo/autoconsent/-/autoconsent-19.6.0.tgz>,
  sha256 `e1deef17c27c3b113b15a6f0085c3d5da496574329592aad5d4819514d0aecfb`
- License: MPL-2.0 (`LICENSE`)

The files are unchanged; only the storage is gzip (`gzip -9n`).

| File | From the package | sha256 stored | sha256 unpacked |
| --- | --- | --- | --- |
| `autoconsent.js.gz` | `dist/autoconsent.cjs.js` | `140d981ff8afc8bea3cda3f37fbeed845de6f6de716e6de888fc162a717c2232` | `7c4e3ee4b71b2de97b575231f59167e82eea25e183e71c92b4ea24ba6c0c861d` |
| `compact-rules.json.gz` | `rules/compact-rules.json` | `c525942a446b2f35c7749206425ddb1b73bd680a5c9c2d93ffbe57be8defcbc4` | `9b5f3005342c05f7abc42ffd4ccf6a793c2d78154dad30f344893c7fe0e42e08` |
| `LICENSE` | `LICENSE` | `fab3dd6bdab226f1c08630b1dd917e11fcb4ec5e1e020e2c16f83a0a13863e85` | the same |

`own.json` and `run.js` are Zephium's own, not part of the package.

## Changed when the script is built

`src/rules.rs` cuts the opt-in methods and the page snippets that no rule uses
out of the library, so the script holds no code that accepts. It adds only the
rules that fit the address of the document.

Zephium never presses a button that agrees (DEC-149, DEC-152). The rules in
`accept-only.txt` have no other way out: their `optOut` steps are replaced by
hiding the banner. Rules that refuse first and agree only as a later way out
are in `LATER_ACCEPT` in `src/rules.rs`; only that click is replaced. What is
hidden is the rule's `prehideSelectors`, else the element of its `detectPopup`,
else the entry in `BANNERS`. A listed rule without any of these is left out.

`accept-only.txt` was made by hand from `rules/autoconsent/*.json`:

1. Take every rule whose `optOut` clicks a selector that its `optIn` clicks
   too, or one that says accept, agree, allow, ok, got it, understood, dismiss,
   continue or confirm, also in other languages.
2. Drop the rules that refuse, that keep only the essential cookies, that
   switch the choices off and then save them, or that press a plain close
   button (close, x, cross and the same in other languages).
3. A single button that is also the opt-in button and has no close in its name
   stays on the list, also when its name says nothing. In doubt a rule is listed.
4. A rule that agrees in only one of its branches goes to `LATER_ACCEPT`.

## Taking a new version

1. Check the archive's hash and run nothing of it.
2. Replace the three files and every value above.
3. Compare `filterCompactRules` in `lib/encoding.ts`, and `detectCmp` in
   `lib/cmps/sourcepoint-frame.ts`, with `src/rules.rs`.
4. Make `accept-only.txt`, `LATER_ACCEPT` and `BANNERS` again as told above.
   The tests fail for a name that is gone, not for a new rule that agrees.
5. Compare the two lists in `run.js` with the library: `PAGE_ANSWERS` names the
   page snippets that refuse without a click of the library, and
   `PAGE_ANSWERING_RULES` its own rules that do so. Only these count as refused
   without a click.
6. Run `cargo test -p zephium-consent --locked`. It fails when a site pattern
   uses a lookahead that `split_lookahead` cannot take apart.
