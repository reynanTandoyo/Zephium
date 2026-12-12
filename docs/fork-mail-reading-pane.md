# Fork finding: Why the Mail reading pane can be blank (T-325)

> **Current state.** Rank 1 below was the cause: commit 49ab4e758 replaced the
> `srcdoc` iframe with a shadow root (`mailShadowDocument`) on a `div.html` in
> the app document, so the sanitiser in `frame/src/domain/mail/sanitize.ts` is
> now the only boundary. Links carry no `href`, only `data-zephium-link=<index>`
> into the sanitiser's list. A click or Enter on one opens the real target as a
> browser tab; when the visible text names another web address
> (`frame/src/features/mail/lib/link-check.ts`) the pane shows the real target and a
> warning and waits for Open (DEC-067, T-731). Since T-799 (DEC-091) the
> pane shows a conversation as one card per message in date order; the open
> message's `div.html` sits in its card under its own header and is as tall as
> its content (no minimum height, no vertical scroll of its own; the pane
> scrolls). The sections below describe the iframe as it was when this
> finding was written.

## 1. How a message body reaches the screen

1. Clicking a row in `MessageList.svelte` calls `store.openRow(row)` in `frame/src/domain/mail/store.svelte.ts`.
2. `store.openRow` sets `store.open = { row, state: "loading", body: null, error: null, remote: { state: "idle", images: {}, error: null } }` and invokes the native IPC command `mail_message(account, folder, uid)`.
3. When `mail_message` returns `ok(body)` (`MailBodyV1`), `store.open` transitions to `state: "ready"` with `body` (`header`, `text`, `html`, `inline_images`, `attachments`, `invitations`, `truncated`).
4. `ReadingPane.svelte` derives:
   - `rendered = body?.html ? sanitizeMailHtml(body.html, { inline, remoteImages }) : null`
   - `frame = rendered ? mailFrameDocument(rendered.html) : null`
   - `segments = !rendered && body?.text ? linkify(body.text) : null`
5. In the template inside `<article class="pane">`:
   - If `frame` is truthy, it renders `<iframe class="html" sandbox="" referrerpolicy="no-referrer" srcdoc={frame}></iframe>`.
   - Else if `segments` is truthy, it renders `<div class="text">...</div>`.
   - Else it renders `<p class="empty">{m.mail_no_body()}</p>`.
6. Layout chain from the shell: `Shell.svelte` renders the mode page inside `.stage-column > main` (`.stage-page`) -> `MailPage.svelte` `.page` -> `.mail` -> `.detail` (`display: flex; flex-direction: column; min-block-size: 0;`) with `.detail > :global(:last-child) { flex: 1; }` -> `ReadingPane.svelte` `<article class="pane">` (`display: flex; flex-direction: column; min-block-size: 0; overflow-y: auto;`) -> `iframe.html` (`flex: 1; min-block-size: 320px; inline-size: 100%;`).

## 2. Ranked possible causes

### Rank 1: `srcdoc` iframe blocked by `frame-src 'none'` / `child-src 'none'` in Chromium / WebView2

- **Evidence in code:** `desktop/tauri.conf.json` sets both `"child-src": "'none'"` and `"frame-src": "'none'"` in `app.security.csp`. `ReadingPane.svelte` renders HTML bodies in `<iframe class="html" sandbox="" srcdoc={frame}>`. While CSP Level 3 specifies that `about:srcdoc` inherits the parent's policy rather than being blocked by `frame-src`, Chromium / WebView2 builds can still refuse or leave an `about:srcdoc` frame blank under strict `frame-src 'none'` / `child-src 'none'` or Tauri's custom protocol origin (`http://tauri.localhost`). This also explains why `Load images` logs `fetch_remote_images ok=true` yet draws nothing: updating `srcdoc` still renders into the blocked/blank iframe.
- **Test to prove or rule out:** Inject the production CSP from `desktop/tauri.conf.json` via `<meta http-equiv="Content-Security-Policy">` in a Chromium component test (`ReadingPanePaint.component.test.ts`), open an HTML message in `MailPage`, and assert `iframe.html` has `width > 200`, `height >= 320`, and fires its `load` event within 2 seconds.

### Rank 2: Collapsed height in the flex/grid chain (`.stage-page` -> `.mail` -> `.detail` -> `.pane` -> `.html` / `.text`)

- **Evidence in code:** `MailPage.svelte` relies on `.detail > :global(:last-child) { flex: 1; }` to size `<ReadingPane />`, and `.pane` has `min-block-size: 0; overflow-y: auto;` with no explicit `block-size: 100%` or `flex: 1 1 auto`. If any ancestor in `.stage-column > main` / `.page` / `.mail` / `.detail` lacks a constrained block size or if a sibling renders after `<ReadingPane />` inside `.detail`, `.detail > :last-child` stops matching `.pane` and both plain-text `.text` and HTML `iframe.html` can collapse to `height: 0` or be clipped.
- **Test to prove or rule out:** Render `MailPage` in a `1400x900` container, open both a plain-text message and an HTML message, and measure `getBoundingClientRect()` on `.detail`, `.pane`, `.text`, and `iframe.html` (asserting non-zero widths/heights and `checkVisibility() === true`).

### Rank 3: Opaque origin with `sandbox=""` preventing stylesheet/paint or `srcdoc` updates

- **Evidence in code:** `<iframe sandbox="" srcdoc={frame}>` runs with an opaque origin and no `allow-same-origin`. `mailFrameDocument` embeds a `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">` and inline `<style>`. If WebView2 treats `srcdoc` updates on an already-mounted `sandbox=""` iframe inconsistently (e.g. when `remote.images` arrives after initial mount), the frame can remain blank even though `srcdoc` changed.
- **Test to prove or rule out:** Assert `iframe.html` fires `load` both on initial HTML open and after `Load images` updates `srcdoc`.

### Rank 4: `open.state` or `MailBodyV1` shape mismatch / sanitiser returning empty

- **Evidence in code:** `ReadingPane.svelte` only renders the body when `open.state` is neither `"loading"` nor `"failed"` AND `header && body` are truthy. Furthermore, if `body.html` is a non-empty string (e.g. whitespace or tags stripped by `sanitizeMailHtml`), `rendered` is truthy even when `rendered.html` is empty, which suppresses the plain-text fallback (`segments = !rendered && body?.text ? ... : null`) and renders an empty `iframe.html`.
- **Test to prove or rule out:** Open a plain-text message (`html: null, text: "..."`), an HTML message, and a message with no body (`html: null, text: null`), asserting `.text` content, `iframe.html` load, and `.empty` visibility respectively.

## 3. Why a plain-text mail does not use the iframe

In `ReadingPane.svelte` lines 59–70 and 207–223:

- `rendered` is `null` whenever `body?.html` is falsy (`null` or `""`).
- `frame` is derived from `rendered`, so `frame` is `null` for plain-text messages.
- `segments` is computed from `linkify(body.text)` when `!rendered && body?.text`.
- The template therefore takes the `{:else if segments}` branch and renders `<div class="text">` directly in the main document DOM, never mounting an `<iframe>`.
- Consequently, if a truly plain-text message is blank, the cause is either layout/visibility (Rank 2) or the server returning an HTML part whose sanitised output is empty (Rank 4), not the iframe CSP.

## 4. What must not change

- The production CSP in `desktop/tauri.conf.json` (`default-src 'self'`, `script-src 'self'`, `frame-src 'none'`, `child-src 'none'`, `object-src 'none'`, `base-uri 'none'`, `form-action 'none'`, `frame-ancestors 'none'`) **must remain fail-closed**.
- The guard test `production_csp_remains_fail_closed_for_privileged_chrome` in `desktop/src/lib.rs` **must not be weakened or modified**.
- Untrusted mail HTML must never execute scripts, load remote network resources directly, or gain access to privileged IPC.
