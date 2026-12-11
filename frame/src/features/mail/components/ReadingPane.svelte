<!--
  The reading pane. Plain text is drawn as text. HTML is sanitised first and
  then drawn in a shadow root, so its styles stay inside; the sanitiser is the
  boundary: no script, no event handler, no form and no network address
  survives it. Remote images wait for "Load images", per message, unless the
  setting `mail.remote_images` says "always" (the same backend fetch runs on
  opening) or "never" (no button): the backend fetches the https ones and they
  are shown as data URLs, so the mail itself never touches the network.
  Links carry no href (the sanitiser keeps an index into its own list), so the
  page never navigates. A click opens the real target as a browser tab; it asks
  first only when the visible text names a different web address than the
  target (DEC-067). Every link is also listed below the message.
-->
<script lang="ts">
  import Attachment01Icon from "@hugeicons/core-free-icons/Attachment01Icon";
  import Cancel01Icon from "@hugeicons/core-free-icons/Cancel01Icon";
  import Link01Icon from "@hugeicons/core-free-icons/Link01Icon";
  import SquareArrowUpRightIcon from "@hugeicons/core-free-icons/SquareArrowUpRightIcon";
  import { commands } from "$shared/ipc/bindings";
  import { preferences } from "$domain/preferences";
  import * as m from "$shared/i18n/messages";
  import {
    displayName,
    formatAddresses,
    inlineImageUrl,
    linkify,
    mailShadowDocument,
    sanitizeAsync,
    sanitizeMailHtml,
    type MailStore,
  } from "$domain/mail";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import { loadPdfPreview } from "$features/pdf";
  import type { MailAttachmentV1, MailBodyV1, MailSaveAllV1 } from "$shared/ipc/bindings";
  import type { MailRow } from "$domain/mail";
  import { linkTextMismatch } from "../lib/link-check";
  import { splitQuoted } from "../lib/quotes";
  import { formatFull, formatSize, formatWhen, reasonText } from "../lib/text";

  let {
    store,
    onpopout,
  }: {
    store: MailStore;
    /** Opens the message in a window of its own (T-714); absent in that window. */
    onpopout?: () => void;
  } = $props();

  const open = $derived(store.open);
  /** The message on screen: changes with the message, not with its state (read, images). */
  const openKey = $derived(open?.row.key ?? null);
  const body = $derived(open?.body ?? null);
  const header = $derived(body?.header ?? open?.row.message ?? null);
  /** The open message waits in Snoozed until then (T-711). */
  const snoozedUntil = $derived(open ? store.snoozedUntil(open.row) : null);
  const whenText = (seconds: number) =>
    new Date(seconds * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

  /** A link the person clicked, waiting to be opened or dismissed. */
  let target = $state<string | null>(null);
  /** The waiting link's visible text names another web address (DEC-067). */
  let targetMismatch = $state(false);
  let saved = $state<Record<number, "saved" | "failed">>({});
  let linksOpen = $state(false);
  let htmlHost = $state<HTMLDivElement | null>(null);

  /** The cleaned message; null until it is ready, so the plain text shows meanwhile (T-465). */
  let rendered = $state<ReturnType<typeof sanitizeMailHtml> | null>(null);

  /** The quoted history of the open message is shown (T-707). */
  let showQuoted = $state(false);
  /** HTML quotes found in the shadow root, folded while `showQuoted` is off. */
  let htmlQuotes = $state(0);

  $effect(() => {
    void open?.row.key;
    target = null;
    targetMismatch = false;
    saved = {};
    savedAll = null;
    preview = null;
    linksOpen = false;
    showQuoted = false;
  });

  // The conversation's other messages as cards above the open one (T-707),
  // oldest first; a card opens in place and reads its body once.
  type Peek =
    { state: "loading" } | { state: "ready"; text: string } | { state: "failed"; error: string };
  let peeks = $state<Record<string, Peek>>({});
  let expanded = $state<Record<string, boolean>>({});

  /** Visible text of a message for its card: the plain part, or the HTML's text. */
  function cardText(body: MailBodyV1): string {
    if (body.text?.trim()) return body.text;
    if (!body.html) return "";
    // An inert document: nothing in it runs or loads.
    const doc = new DOMParser().parseFromString(body.html, "text/html");
    return (doc.body?.textContent ?? "").replace(/\n{3,}/gu, "\n\n").trim();
  }

  async function toggleCard(row: MailRow) {
    const next = !expanded[row.key];
    expanded = { ...expanded, [row.key]: next };
    if (!next || peeks[row.key]?.state === "ready" || peeks[row.key]?.state === "loading") return;
    peeks = { ...peeks, [row.key]: { state: "loading" } };
    const outcome = await store.peekBody(row);
    if (outcome.ok === "aborted") return;
    peeks = {
      ...peeks,
      [row.key]: outcome.ok
        ? { state: "ready", text: splitQuoted(cardText(outcome.value)).fresh }
        : { state: "failed", error: outcome.error },
    };
  }
  // Cleared per message only: a state change of the same message keeps its copy.
  $effect(() => {
    void openKey;
    rendered = null;
  });

  const remote = $derived(open?.remote ?? null);
  const inline = $derived(
    new Map(
      (body?.inline_images ?? []).flatMap((image) => {
        const url = inlineImageUrl(image.content_type, image.data_base64);
        return url ? [[image.content_id.replace(/^<|>$/gu, ""), url] as const] : [];
      }),
    ),
  );
  // Cleaned in a worker, so a large message does not freeze the reader. A
  // newer run (another message, or the images changed) makes this one stale.
  function hasVisibleHtmlContent(html: string): boolean {
    if (/<(?:img|svg|video|audio|canvas|iframe|hr|table|object|embed)\b/i.test(html)) {
      return true;
    }
    const text = html
      .replace(/<[^>]*>/g, "")
      .replace(/&nbsp;|&#160;|&#xa0;/gi, " ")
      .trim();
    return text.length > 0;
  }

  let cleaning = 0;
  $effect(() => {
    const html = body?.html;
    const key = openKey;
    const ticket = ++cleaning;
    if (!html || !key) {
      rendered = null;
      return;
    }
    const options = { inline, remoteImages: new Map(Object.entries(remote?.images ?? {})) };
    void sanitizeAsync(html, options, key).then((result) => {
      if (ticket !== cleaning) return;
      rendered = result && hasVisibleHtmlContent(result.html) ? result : null;
    });
  });
  const frame = $derived(rendered ? mailShadowDocument(rendered.html) : null);

  $effect(() => {
    if (htmlHost && frame !== null) {
      const root = htmlHost.shadowRoot ?? htmlHost.attachShadow({ mode: "open" });
      root.innerHTML = frame;
      // Links have no href, so they are made reachable by keyboard by hand.
      for (const anchor of root.querySelectorAll<HTMLElement>("a[data-zephium-link]")) {
        anchor.tabIndex = 0;
        anchor.setAttribute("role", "link");
      }
      htmlQuotes = outerQuotes(root).length;
    }
  });

  /** Quoted history in the HTML: the blockquotes not inside another one. */
  function outerQuotes(root: ShadowRoot): HTMLElement[] {
    return [...root.querySelectorAll<HTMLElement>("blockquote")].filter(
      (quote) => !quote.parentElement?.closest("blockquote"),
    );
  }

  // Folds or shows the HTML quotes; the sanitised markup itself is unchanged.
  $effect(() => {
    const root = htmlHost?.shadowRoot;
    if (!root || frame === null) return;
    void htmlQuotes;
    for (const quote of outerQuotes(root)) quote.hidden = !showQuoted;
  });

  /** The sanitised link under an event inside the shadow root, with its visible text. */
  function linkAt(event: Event): { url: string; text: string } | null {
    const list = rendered?.links;
    if (!list) return null;
    for (const node of event.composedPath()) {
      if (node === htmlHost) break;
      if (!(node instanceof HTMLElement)) continue;
      const index = node.getAttribute("data-zephium-link");
      if (index === null) continue;
      const url = list[Number(index)];
      return url === undefined ? null : { url, text: node.textContent ?? "" };
    }
    return null;
  }

  /** Opens a link at once, or holds it for a look when its text disguises the target. */
  function follow(link: { url: string; text: string }) {
    if (linkTextMismatch(link.text, link.url)) {
      target = link.url;
      targetMismatch = true;
      return;
    }
    target = link.url;
    targetMismatch = false;
    openTarget();
  }

  function onBodyClick(event: MouseEvent) {
    if (event.button !== 0 && event.button !== 1) return;
    const link = linkAt(event);
    if (!link) return;
    event.preventDefault();
    follow(link);
  }

  function onBodyKey(event: KeyboardEvent) {
    if (event.key !== "Enter" || event.isComposing) return;
    const link = linkAt(event);
    if (!link) return;
    event.preventDefault();
    follow(link);
  }
  /** Remote images that are still not shown (not asked for, refused, or not https). */
  const imagesLeft = $derived(rendered ? rendered.remoteImages - rendered.remoteLoaded : 0);
  /** The plain text split into the new part and its trailing quote (T-707). */
  const split = $derived(!rendered && body?.text ? splitQuoted(body.text) : null);
  const segments = $derived(split ? linkify(split.fresh) : null);
  const quotedSegments = $derived(split?.quoted ? linkify(split.quoted) : null);
  const links = $derived(
    rendered
      ? [...new Set(rendered.links)]
      : [...(segments ?? []), ...(quotedSegments ?? [])].flatMap((s) => (s.url ? [s.url] : [])),
  );
  /** Calendar invitation sources for the message, parts that name a method first. */
  const invitationSources = $derived.by(() => {
    const account = open ? store.account(open.row.account) : undefined;
    if (!open || !account || !body || !body.invitations.length) return null;
    const ordered = [...body.invitations].sort(
      (a, b) => Number(Boolean(b.method)) - Number(Boolean(a.method)),
    );
    const own = [account.email, ...(account.aliases ?? [])];
    return ordered.map((part) => ({
      account: open.row.account,
      folder: open.row.folder,
      uid: open.row.message.uid,
      part: part.part,
      from: body.header.from,
      messageId: body.header.message_id,
      own,
      ownName: account.display_name,
    }));
  });
  const attachments = $derived((body?.attachments ?? []).filter((a) => !a.inline || !a.content_id));
  const thread = $derived(
    open ? store.threads.find((t) => t.rows.some((row) => row.key === open.row.key)) : undefined,
  );

  function loadImages() {
    if (rendered) void store.loadRemoteImages(rendered.remoteUrls);
  }

  const imagePolicy = $derived(preferences.value("mail.remote_images"));
  /** Encrypted mail never fetches remote images: a fetch tells the sender it was read (T-712). */
  const encrypted = $derived(body?.security?.encrypted ?? false);

  // "Always": ask the backend once per opened message. A refusal (a private
  // window is in front, offline) leaves the state "failed" and is not retried
  // here; the banner and its button stay for a manual try.
  $effect(() => {
    if (imagePolicy !== "always" || !rendered || rendered.remoteUrls.length === 0) return;
    if (encrypted) return;
    if (remote?.state !== "idle") return;
    loadImages();
  });

  /** Opens the shown target as a browser tab; the pane itself never navigates. */
  function openTarget() {
    // A mail address opens Mail's own compose, never another application.
    if (target && /^mailto:/iu.test(target)) void store.composeFromLink(target);
    else if (target) void commands.browserOpenUrl(target, true);
    target = null;
    targetMismatch = false;
  }

  // Previews (T-708): images and PDFs up to 10 MiB, read once per click and
  // never kept. The backend decides the kind from the bytes.
  type Preview = { part: number; name: string } & (
    | { state: "loading" }
    | { state: "image"; src: string }
    | { state: "pdf"; bytes: Uint8Array }
    | { state: "failed" }
  );
  let preview = $state.raw<Preview | null>(null);
  let savedAll = $state<MailSaveAllV1 | "failed" | null>(null);
  const PREVIEW_LIMIT = 10 * 1024 * 1024;

  function previewable(attachment: MailAttachmentV1): boolean {
    if (attachment.size > PREVIEW_LIMIT) return false;
    const type = attachment.content_type.toLowerCase();
    if (/^image\/(png|jpe?g|gif|webp)$/u.test(type) || type === "application/pdf") return true;
    return /\.(png|jpe?g|gif|webp|pdf)$/iu.test(attachment.filename);
  }

  function decode(base64: string): Uint8Array {
    const text = atob(base64);
    const bytes = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i += 1) bytes[i] = text.charCodeAt(i);
    return bytes;
  }

  async function togglePreview(attachment: MailAttachmentV1) {
    if (!open) return;
    if (preview?.part === attachment.part) {
      preview = null;
      return;
    }
    const row = open.row;
    const part = attachment.part;
    const name = attachment.filename || m.mail_attachment_unnamed();
    preview = { part, name, state: "loading" };
    const outcome = await store.attachmentPreview(row, part);
    if (preview?.part !== part || open?.row.key !== row.key) return;
    if (!outcome.ok) {
      preview = { part, name, state: "failed" };
      return;
    }
    const { content_type: type, data_base64: data } = outcome.value;
    preview =
      type === "application/pdf"
        ? { part, name, state: "pdf", bytes: decode(data) }
        : { part, name, state: "image", src: `data:${type};base64,${data}` };
  }

  async function saveAll() {
    if (!open) return;
    const outcome = await store.saveAttachments(
      open.row,
      attachments.map((attachment) => attachment.part),
    );
    savedAll = outcome === null ? "failed" : outcome.outcome === "cancelled" ? null : outcome;
  }

  async function save(part: number) {
    if (!open) return;
    const outcome = await store.saveAttachment(open.row, part);
    if (outcome === "saved") saved = { ...saved, [part]: "saved" };
    else if (outcome === null) saved = { ...saved, [part]: "failed" };
  }
</script>

<article class="pane" data-mail-reading aria-label={header?.subject || m.mail_no_subject()}>
  {#if !open}
    <p class="empty">{m.mail_select_message()}</p>
  {:else if open.state === "loading"}
    <p class="empty" role="status">{m.mail_loading()}</p>
  {:else if open.state === "failed"}
    <div class="empty" role="alert">
      <p>{m.mail_open_failed({ reason: reasonText(open.error ?? "internal") })}</p>
      <Button onclick={() => void store.openRow(open.row)}>{m.mail_retry()}</Button>
    </div>
  {:else if header && body}
    <header>
      <div class="title">
        <h2>{header.subject || m.mail_no_subject()}</h2>
        {#if onpopout}<span data-print-skip
            ><IconButton
              icon={SquareArrowUpRightIcon}
              label={m.mail_pop_out()}
              onclick={onpopout}
            /></span
          >{/if}
      </div>
      <dl>
        <dt>{m.mail_from()}</dt>
        <dd>{formatAddresses(header.from) || m.mail_no_sender()}</dd>
        {#if header.to.length}<dt>{m.mail_to()}</dt>
          <dd>{formatAddresses(header.to)}</dd>{/if}
        {#if header.cc.length}<dt>{m.mail_cc()}</dt>
          <dd>{formatAddresses(header.cc)}</dd>{/if}
        <dt>{m.mail_date()}</dt>
        <dd>{formatFull(header.date)}</dd>
      </dl>
    </header>

    {#if body.security}
      <!-- Loaded only for signed or encrypted mail (T-712). -->
      {#await import("./SecurityBanner.svelte") then { default: SecurityBanner }}
        {#if body.security}<SecurityBanner security={body.security} />{/if}
      {/await}
    {/if}

    {#if snoozedUntil !== null && open}
      <div class="banner" data-print-skip role="status">
        <span>{m.mail_snooze_until({ when: whenText(snoozedUntil) })}</span>
        <Button size="compact" onclick={() => open && void store.unsnooze(open.row)}>
          {m.mail_snooze_return()}
        </Button>
      </div>
    {/if}

    {#if thread && thread.rows.length > 1}
      <section
        class="conversation"
        data-print-skip
        aria-label={m.mail_thread_count({ count: thread.rows.length })}
      >
        <ol>
          {#each thread.rows.toSorted((a, b) => (a.message.date ?? 0) - (b.message.date ?? 0)) as row (row.key)}
            {#if row.key !== open.row.key}
              {@const peek = peeks[row.key]}
              <li class="card">
                <button
                  type="button"
                  class="card-head"
                  aria-expanded={expanded[row.key] ?? false}
                  onclick={() => void toggleCard(row)}
                >
                  <span class="who">{displayName(row.message.from[0])}</span>
                  <span class="when">{formatWhen(row.message.date)}</span>
                  {#if !expanded[row.key]}<span class="snip">{row.message.snippet}</span>{/if}
                </button>
                {#if expanded[row.key]}
                  <div class="card-body">
                    {#if !peek || peek.state === "loading"}
                      <p class="card-note" role="status">{m.mail_loading()}</p>
                    {:else if peek.state === "failed"}
                      <p class="card-note card-error" role="alert">
                        {m.mail_open_failed({ reason: reasonText(peek.error as never) })}
                      </p>
                    {:else}
                      <p class="card-text">{peek.text || m.mail_no_body()}</p>
                    {/if}
                    <Button size="compact" variant="ghost" onclick={() => void store.openRow(row)}
                      >{m.mail_thread_open()}</Button
                    >
                  </div>
                {/if}
              </li>
            {/if}
          {/each}
        </ol>
      </section>
    {/if}

    {#if rendered && imagesLeft > 0}
      <div class="banner" data-print-skip role="status">
        {#if remote?.state === "failed"}
          <span>{m.mail_images_failed({ reason: reasonText(remote.error ?? "internal") })}</span>
        {:else if remote?.state === "ready"}
          <span>{m.mail_images_partial()}</span>
        {:else}
          <span>{m.mail_images_blocked()}</span>
        {/if}
        {#if remote?.state !== "ready" && rendered.remoteUrls.length > 0 && imagePolicy !== "never" && !encrypted}
          <Button size="compact" pending={remote?.state === "loading"} onclick={loadImages}>
            {m.mail_load_images()}
          </Button>
        {/if}
      </div>
    {/if}
    {#if body.truncated}<p class="banner" role="status">{m.mail_truncated()}</p>{/if}

    {#if invitationSources && open}
      <!-- Loaded only for messages that carry invitations; keyed so another message starts afresh. -->
      {#key open.row.key}
        {#await import("./InvitationList.svelte") then { default: InvitationList }}
          <InvitationList sources={invitationSources} />
        {/await}
      {/key}
    {/if}

    {#if target}
      <div class="target" data-print-skip role="alertdialog" aria-label={m.mail_link_target()}>
        <span class="label">{m.mail_link_target()}</span>
        <code class="url">{target}</code>
        {#if targetMismatch}<span class="warn">{m.mail_link_mismatch()}</span>{/if}
        <Button variant="primary" size="compact" onclick={openTarget}>{m.mail_link_open()}</Button>
        <Button
          variant="ghost"
          size="compact"
          onclick={() => {
            target = null;
            targetMismatch = false;
          }}>{m.mail_settings_cancel()}</Button
        >
      </div>
    {/if}

    {#if frame}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        bind:this={htmlHost}
        class="html"
        role="region"
        aria-label={m.mail_body_frame()}
        onclick={onBodyClick}
        onauxclick={onBodyClick}
        onkeydown={onBodyKey}
      ></div>
      {#if htmlQuotes > 0}
        <Button
          class="quote-toggle"
          size="compact"
          variant="ghost"
          aria-expanded={showQuoted}
          onclick={() => (showQuoted = !showQuoted)}
          >{showQuoted ? m.mail_quote_hide() : m.mail_quote_show()}</Button
        >
      {/if}
    {:else if segments}
      <div class="text">
        {#each segments as part, at (at)}{#if part.url}<button
              type="button"
              class="link"
              title={part.url}
              onclick={() => follow({ url: part.url, text: part.text })}>{part.text}</button
            >{:else}{part.text}{/if}{/each}
      </div>
      {#if quotedSegments}
        <Button
          class="quote-toggle"
          size="compact"
          variant="ghost"
          aria-expanded={showQuoted}
          onclick={() => (showQuoted = !showQuoted)}
          >{showQuoted ? m.mail_quote_hide() : m.mail_quote_show()}</Button
        >
        {#if showQuoted}
          <div class="text quoted">
            {#each quotedSegments as part, at (at)}{#if part.url}<button
                  type="button"
                  class="link"
                  title={part.url}
                  onclick={() => follow({ url: part.url, text: part.text })}>{part.text}</button
                >{:else}{part.text}{/if}{/each}
          </div>
        {/if}
      {/if}
    {:else}
      <p class="empty">{m.mail_no_body()}</p>
    {/if}

    {#if links.length && rendered}
      <details class="links" data-print-skip bind:open={linksOpen}>
        <summary
          ><Icon icon={Link01Icon} size={14} /> {m.mail_links_title()} ({links.length})</summary
        >
        <ul>
          {#each links as url (url)}
            <li>
              <button type="button" class="link" title={url} onclick={() => (target = url)}
                >{url}</button
              >
            </li>
          {/each}
        </ul>
      </details>
    {/if}

    {#if attachments.length}
      <section class="attachments" aria-label={m.mail_attachments()}>
        <div class="attachments-head">
          <h3>{m.mail_attachments()}</h3>
          {#if attachments.length > 1}
            <Button
              size="compact"
              aria-label={m.mail_attachments_save_all_label({ count: attachments.length })}
              onclick={() => void saveAll()}>{m.mail_attachments_save_all()}</Button
            >
          {/if}
          {#if savedAll === "failed"}
            <span class="bad" role="status">{m.mail_attachment_failed()}</span>
          {:else if savedAll && savedAll.failed > 0}
            <span class="bad" role="status"
              >{m.mail_attachments_saved_some({
                count: savedAll.saved,
                failed: savedAll.failed,
              })}</span
            >
          {:else if savedAll}
            <span class="ok" role="status"
              >{m.mail_attachments_saved_count({ count: savedAll.saved })}</span
            >
          {/if}
        </div>
        <ul>
          {#each attachments as attachment (attachment.part)}
            <li>
              <Icon icon={Attachment01Icon} size={14} />
              <span class="file">{attachment.filename || m.mail_attachment_unnamed()}</span>
              <span class="size">{formatSize(attachment.size)}</span>
              {#if previewable(attachment)}
                <Button
                  size="compact"
                  variant="ghost"
                  aria-label={m.mail_preview_label({
                    name: attachment.filename || m.mail_attachment_unnamed(),
                  })}
                  aria-expanded={preview?.part === attachment.part}
                  onclick={() => void togglePreview(attachment)}>{m.mail_preview()}</Button
                >
              {/if}
              <Button
                size="compact"
                aria-label={m.mail_attachment_save({ name: attachment.filename })}
                onclick={() => void save(attachment.part)}>{m.mail_save()}</Button
              >
              {#if saved[attachment.part] === "saved"}<span class="ok" role="status"
                  >{m.mail_attachment_saved()}</span
                >{/if}
              {#if saved[attachment.part] === "failed"}<span class="bad" role="status"
                  >{m.mail_attachment_failed()}</span
                >{/if}
            </li>
          {/each}
        </ul>
        {#if preview}
          <section
            class="preview"
            data-print-skip
            aria-label={m.mail_preview_label({ name: preview.name })}
          >
            <div class="preview-head">
              <span class="file">{preview.name}</span>
              <IconButton
                icon={Cancel01Icon}
                label={m.mail_preview_close()}
                onclick={() => (preview = null)}
              />
            </div>
            {#if preview.state === "loading"}
              <p class="note" role="status">{m.mail_loading()}</p>
            {:else if preview.state === "image"}
              <img src={preview.src} alt={preview.name} />
            {:else if preview.state === "pdf"}
              {#await loadPdfPreview() then { default: PdfPreview }}
                <PdfPreview bytes={preview.bytes} name={preview.name} />
              {/await}
            {:else}
              <p class="bad" role="alert">{m.mail_preview_failed()}</p>
            {/if}
          </section>
        {/if}
      </section>
    {/if}
  {/if}
</article>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    block-size: 100%;
    min-block-size: 0;
    min-inline-size: 0;
    overflow-y: auto;
    color: var(--color-text);
  }

  .empty {
    display: grid;
    place-items: center;
    align-content: center;
    gap: 12px;
    flex: 1;
    margin: 0;
    padding: 24px;
    color: var(--color-muted);
    font-size: var(--text-body);
    text-align: center;
  }

  header {
    display: grid;
    gap: 8px;
    padding: 16px 20px 12px;
    border-block-end: 1px solid var(--color-border);
  }

  .title {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: var(--text-object-title);
    font-weight: 600;
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }

  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 2px 12px;
    margin: 0;
    font-size: var(--text-label);
  }

  dt {
    color: var(--color-faint);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  /* The conversation's other messages, folded to one line each (T-707). */
  .conversation {
    border-block-end: 1px solid var(--color-border);
  }

  .conversation ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .card + .card {
    border-block-start: 1px solid var(--color-border);
  }

  .card-head {
    display: grid;
    grid-template-columns: minmax(0, auto) auto minmax(0, 1fr);
    align-items: baseline;
    gap: 8px;
    inline-size: 100%;
    padding: 8px 20px;
    border: 0;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    text-align: start;
    cursor: pointer;
  }

  .card-head:hover {
    background: var(--color-fill);
  }

  .card-head .who {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card-head .when,
  .card-head .snip {
    overflow: hidden;
    color: var(--color-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card-body {
    display: grid;
    justify-items: start;
    gap: 6px;
    padding: 0 20px 10px;
  }

  .card-text {
    margin: 0;
    max-block-size: 240px;
    overflow: auto;
    font-size: var(--text-body);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .card-note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .card-error {
    color: var(--color-danger);
  }

  .pane :global(.quote-toggle) {
    margin-inline: 20px;
    justify-self: start;
  }

  .text.quoted {
    padding-block-start: 4px;
    color: var(--color-muted);
  }

  .banner,
  .target {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 12px;
    margin: 0;
    padding: 8px 20px;
    border-block-end: 1px solid var(--color-border);
    background: var(--color-fill);
    font-size: var(--text-label);
  }

  .banner span {
    flex: 1;
  }

  .target .label {
    color: var(--color-muted);
  }

  .target .warn {
    flex: 1 1 100%;
    order: 4;
    color: var(--color-warning);
  }

  .url {
    flex: 1 1 100%;
    order: 3;
    padding: 4px 8px;
    border-radius: var(--radius-inset);
    background: var(--color-field);
    font-family: var(--font-mono);
    font-size: var(--text-label);
    overflow-wrap: anywhere;
    user-select: all;
  }

  .html {
    flex: 1 1 auto;
    block-size: 100%;
    min-block-size: 320px;
    inline-size: 100%;
    overflow: auto;
    border: 0;
    background: var(--color-surface);
  }

  /* Plain text reads in the interface face at the body size, like the card text
     above. pre-wrap keeps the message's own line breaks and spacing. */
  .text {
    margin: 0;
    padding: 16px 20px;
    font-family: var(--font-sans);
    font-size: var(--text-body);
    font-weight: 400;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-text);
    font: inherit;
    text-align: start;
    text-decoration: underline;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .card-head:focus-visible,
  .link:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }

  .links,
  .attachments {
    padding: 8px 20px;
    border-block-start: 1px solid var(--color-border);
    font-size: var(--text-label);
  }

  .links summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--color-muted);
    cursor: pointer;
  }

  ul {
    display: grid;
    gap: 4px;
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
  }

  h3 {
    margin: 0;
    color: var(--color-faint);
    font-size: var(--text-caption);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .attachments-head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-block-size: 28px;
  }

  .preview {
    display: grid;
    gap: 6px;
    margin-block-start: 8px;
    padding: 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-inset);
  }

  .preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-inline-size: 0;
  }

  .preview img {
    justify-self: center;
    max-inline-size: 100%;
    max-block-size: 70vh;
    object-fit: contain;
  }

  .note {
    margin: 0;
    color: var(--color-muted);
  }

  .attachments li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .file {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .size {
    color: var(--color-faint);
    font-variant-numeric: tabular-nums;
  }

  .ok {
    color: var(--color-muted);
  }

  .bad {
    color: var(--color-danger);
  }
</style>
