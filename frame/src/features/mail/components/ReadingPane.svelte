<!--
  The reading pane: a conversation, one card per message in date order, the
  open message among them (T-707, T-799). The subject heads the pane once.
  Every card leads with its own header (sender, date, recipients) right above
  its own body; a folded card shows the sender, a short date and one line of
  the text, and opens in place. The open message's body grows to its full
  height and the pane scrolls, never the body. What belongs to a message (the
  image notice, quoted text, links, files) sits in that message's card.

  Plain text is drawn as text. HTML is sanitised first and then drawn in a
  shadow root, so its styles stay inside; the sanitiser is the boundary: no
  script, no event handler, no form and no network address survives it.
  Remote images wait for "Load images", per message, unless the setting
  `mail.remote_images` says "always" (the same backend fetch runs on opening)
  or "never" (no button): the backend fetches the https ones and they are
  shown as data URLs, so the mail itself never touches the network. Links
  carry no href (the sanitiser keeps an index into its own list), so the page
  never navigates. A click opens the real target as a browser tab; it asks
  first only when the visible text names a different web address than the
  target (DEC-067). Every link is also listed below the message.
-->
<script lang="ts">
  import Link01Icon from "@hugeicons/core-free-icons/Link01Icon";
  import SquareArrowUpRightIcon from "@hugeicons/core-free-icons/SquareArrowUpRightIcon";
  import { tick } from "svelte";
  import { commands } from "$shared/ipc/bindings";
  import { preferences } from "$domain/preferences";
  import { formatDateTime } from "$domain/time";
  import * as m from "$shared/i18n/messages";
  import {
    displayName,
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
  import type {
    MailAddressV1,
    MailAttachmentV1,
    MailBodyV1,
    MailInlineImageV1,
    MailMessageV1,
  } from "$shared/ipc/bindings";
  import type { MailRow } from "$domain/mail";
  import AttachmentList from "./AttachmentList.svelte";
  import Recipients from "./Recipients.svelte";
  import { listedAttachments } from "../lib/attachments";
  import { linkTextMismatch } from "../lib/link-check";
  import { splitQuoted } from "../lib/quotes";
  import { senderHue, senderInitials } from "../lib/sender";
  import { formatFull, formatStamp, formatWhen, reasonText } from "../lib/text";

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
  const whenText = (seconds: number) => formatDateTime(new Date(seconds * 1000));

  /** A link the person clicked, waiting to be opened or dismissed. */
  let target = $state<string | null>(null);
  /** The waiting link's visible text names another web address (DEC-067). */
  let targetMismatch = $state(false);
  let targetCancel = $state<HTMLButtonElement | undefined>();
  let linksOpen = $state(false);
  let htmlHost = $state<HTMLDivElement | null>(null);
  let pane = $state<HTMLElement | null>(null);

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
    linksOpen = false;
    showQuoted = false;
  });

  /** The pictures a body can draw for its `cid:` references, by bare Content-ID. */
  function drawnImages(images: readonly MailInlineImageV1[]): Map<string, string> {
    return new Map(
      images.flatMap((image) => {
        const url = inlineImageUrl(image.content_type, image.data_base64);
        return url ? [[image.content_id.replace(/^<|>$/gu, ""), url] as const] : [];
      }),
    );
  }

  // The conversation's other messages are cards around the open one (T-707),
  // oldest first; a card opens in place and reads its body once.
  type Peek =
    | { state: "loading" }
    | { state: "ready"; text: string; quoted: string | null; attachments: MailAttachmentV1[] }
    | { state: "failed"; error: string };
  let peeks = $state<Record<string, Peek>>({});
  let expanded = $state<Record<string, boolean>>({});
  let peekQuoted = $state<Record<string, boolean>>({});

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
    if (!outcome.ok) {
      peeks = { ...peeks, [row.key]: { state: "failed", error: outcome.error } };
      return;
    }
    const value = outcome.value;
    const parts = splitQuoted(cardText(value));
    peeks = {
      ...peeks,
      [row.key]: {
        state: "ready",
        text: parts.fresh,
        quoted: parts.quoted,
        attachments: listedAttachments(
          value.attachments,
          drawnImages(value.inline_images),
          value.html,
        ),
      },
    };
  }
  // Cleared per message only: a state change of the same message keeps its copy.
  $effect(() => {
    void openKey;
    rendered = null;
  });

  const remote = $derived(open?.remote ?? null);
  const inline = $derived(drawnImages(body?.inline_images ?? []));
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
  /** The files of the open message, without the pictures its HTML draws (T-799). */
  const attachments = $derived(body ? listedAttachments(body.attachments, inline, body.html) : []);
  const thread = $derived(
    open ? store.threads.find((t) => t.rows.some((row) => row.key === open.row.key)) : undefined,
  );
  /** Every message of the conversation, oldest first; a lone message is its own chain. */
  const chain = $derived.by((): MailRow[] => {
    if (!open) return [];
    if (!thread || thread.rows.length < 2) return [open.row];
    return thread.rows.toSorted(
      (a, b) => (a.message.date ?? 0) - (b.message.date ?? 0) || a.message.uid - b.message.uid,
    );
  });

  /** Gap above the open card when the pane scrolls to it. */
  const CARD_GAP = 8;
  /** How much of the open card must show under the cards above it before the pane scrolls. */
  const OPEN_CARD_VISIBLE = 160;
  /** The message the pane was last placed for. */
  let placedFor: string | null = null;

  // A new message starts at the top of the pane. In a conversation the open
  // card comes into view: the pane scrolls to it when the cards above would
  // leave too little of it on screen. Placed once per message, instantly.
  $effect(() => {
    const key = openKey;
    const scroller = pane;
    const many = chain.length > 1;
    if (!key) {
      placedFor = null;
      return;
    }
    if (!scroller || placedFor === key) return;
    placedFor = key;
    void tick().then(() => {
      if (openKey !== key) return;
      const card = many ? scroller.querySelector<HTMLElement>("[data-open-card]") : null;
      const fits = !card || card.offsetTop + OPEN_CARD_VISIBLE <= scroller.clientHeight;
      scroller.scrollTop = fits || !card ? 0 : Math.max(0, card.offsetTop - CARD_GAP);
    });
  });

  /** Scrolls the reading pane to a specific message's card (T-942). */
  export function scrollToMessage(key: string) {
    placedFor = key;
    void tick().then(() => {
      const scroller = pane;
      if (!scroller) return;
      const card = scroller.querySelector<HTMLElement>(`[data-message-key="${CSS.escape(key)}"]`);
      if (!card) return;
      scroller.scrollTop = Math.max(0, card.offsetTop - CARD_GAP);
    });
  }

  function loadImages() {
    if (rendered) void store.loadRemoteImages(rendered.remoteUrls);
  }

  const imagePolicy = $derived(preferences.value("mail.remote_images"));
  /** Encrypted mail never fetches remote images: a fetch tells the sender it was read (T-712). */
  const encrypted = $derived(body?.security?.encrypted ?? false);

  // "Always": ask the backend once per opened message. A refusal (a private
  // window is in front, offline) leaves the state "failed" and is not retried
  // here; the notice and its button stay for a manual try.
  $effect(() => {
    if (imagePolicy !== "always" || !rendered || rendered.remoteUrls.length === 0) return;
    if (encrypted) return;
    if (remote?.state !== "idle") return;
    loadImages();
  });

  /**
   * What the image notice of the open card says. Once a message has remote
   * images the notice keeps its place: after "Load images" it says the images
   * are shown instead of leaving, so the body does not jump (DEC-022). With
   * "always" the images are on their way at once, so it shows only when some
   * could not come. When nothing can be asked for, it says why: encrypted
   * mail, the Never setting, or addresses that cannot be loaded safely.
   */
  type ImageNotice =
    "blocked" | "shown" | "partial" | "failed" | "encrypted" | "never" | "unfetchable";
  const imageNotice = $derived.by((): ImageNotice | null => {
    if (!rendered || rendered.remoteImages === 0) return null;
    const automatic = imagePolicy === "always" && !encrypted && rendered.remoteUrls.length > 0;
    if (remote?.state === "failed") return "failed";
    if (remote?.state === "ready") return imagesLeft > 0 ? "partial" : automatic ? null : "shown";
    if (encrypted) return "encrypted";
    if (imagePolicy === "never") return "never";
    if (rendered.remoteUrls.length === 0) return "unfetchable";
    return automatic ? null : "blocked";
  });
  const canLoadImages = $derived(
    !!rendered &&
      remote?.state !== "ready" &&
      rendered.remoteUrls.length > 0 &&
      imagePolicy !== "never" &&
      !encrypted,
  );

  /** Opens the shown target as a browser tab; the pane itself never navigates. */
  function openTarget() {
    // A mail address opens Mail's own compose, never another application.
    if (target && /^mailto:/iu.test(target)) void store.composeFromLink(target);
    else if (target) void commands.browserOpenUrl(target, true);
    target = null;
    targetMismatch = false;
  }

  function dismissTarget() {
    target = null;
    targetMismatch = false;
  }

  function onTargetKey(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.isComposing) return;
    // Handled here, so Mail's own Escape does not also leave the message.
    event.preventDefault();
    event.stopPropagation();
    dismissTarget();
  }

  // The question about a link takes the focus, so a keyboard can answer it.
  // Cancel holds it: an Enter still held from the link, or pressed without
  // reading, never opens a target whose text named another site (DEC-067).
  $effect(() => {
    if (target && targetCancel) targetCancel.focus({ preventScroll: true });
  });

  const isoDate = (seconds: number | null) =>
    seconds === null ? undefined : new Date(seconds * 1000).toISOString();
  /** The sender's address under the name, when the name is not the address itself. */
  const senderAddress = (message: MailMessageV1) =>
    message.from[0]?.name?.trim() ? message.from[0].email : "";
</script>

{#snippet avatar(address: MailAddressV1 | undefined)}
  <!-- Off paper: white letters on a fill that print drops. -->
  <span
    class="avatar"
    aria-hidden="true"
    data-print-skip
    style:--hue-top={`var(--avatar-${senderHue(address)}-top)`}
    style:--hue-bottom={`var(--avatar-${senderHue(address)}-bottom)`}
    >{senderInitials(address)}</span
  >
{/snippet}

{#snippet headParts(message: MailMessageV1, sub: string, when: string)}
  {@render avatar(message.from[0])}
  <span class="who">{displayName(message.from[0]) || m.mail_no_sender()}</span>
  <time class="when" datetime={isoDate(message.date)} title={formatFull(message.date)}>{when}</time>
  <span class="sub">{sub}</span>
{/snippet}

{#snippet recipients(message: MailMessageV1)}
  {#if message.to.length || message.cc.length}
    <dl class="recipients">
      {#if message.to.length}<Recipients label={m.mail_to()} addresses={message.to} />{/if}
      {#if message.cc.length}<Recipients label={m.mail_cc()} addresses={message.cc} />{/if}
    </dl>
  {/if}
{/snippet}

{#snippet textParts(
  parts: ReturnType<typeof linkify>,
)}{#each parts as part, at (at)}{#if part.url}<button
        type="button"
        class="link"
        title={part.url}
        onclick={() => follow({ url: part.url, text: part.text })}>{part.text}</button
      >{:else}{part.text}{/if}{/each}{/snippet}

{#snippet quoteToggle(shown: boolean, toggle: () => void)}
  <Button class="quote-toggle" size="compact" variant="ghost" aria-expanded={shown} onclick={toggle}
    >{shown ? m.mail_quote_hide() : m.mail_quote_show()}</Button
  >
{/snippet}

{#snippet peekCard(row: MailRow)}
  {@const isOpen = expanded[row.key] ?? false}
  {@const peek = peeks[row.key]}
  <li class="card" data-print-skip data-message-key={row.key} data-expanded={isOpen || undefined}>
    <button type="button" class="head" aria-expanded={isOpen} onclick={() => void toggleCard(row)}>
      {@render headParts(
        row.message,
        isOpen ? senderAddress(row.message) : row.message.snippet,
        isOpen ? formatStamp(row.message.date) : formatWhen(row.message.date),
      )}
    </button>
    {#if isOpen}
      <div class="card-body">
        {@render recipients(row.message)}
        {#if !peek || peek.state === "loading"}
          <p class="note-body" role="status">{m.mail_loading()}</p>
        {:else if peek.state === "failed"}
          <p class="note-body bad" role="alert">
            {m.mail_open_failed({ reason: reasonText(peek.error as never) })}
          </p>
        {:else}
          {#if peek.text}
            <div class="text">{@render textParts(linkify(peek.text))}</div>
          {:else}
            <p class="note-body">{m.mail_no_body()}</p>
          {/if}
          {#if peek.quoted}
            {@const quoted = peekQuoted[row.key] ?? false}
            {@render quoteToggle(quoted, () => {
              peekQuoted = { ...peekQuoted, [row.key]: !quoted };
            })}
            {#if quoted}
              <div class="text quoted">{@render textParts(linkify(peek.quoted))}</div>
            {/if}
          {/if}
          {#if peek.attachments.length}
            <AttachmentList {store} {row} attachments={peek.attachments} />
          {/if}
        {/if}
        <div class="card-actions">
          <Button size="compact" variant="ghost" onclick={() => void store.openRow(row)}
            >{m.mail_thread_open()}</Button
          >
        </div>
      </div>
    {/if}
  </li>
{/snippet}

{#snippet notices(opened: MailBodyV1)}
  {#if opened.security || snoozedUntil !== null || imageNotice || opened.truncated}
    <div class="notices">
      {#if opened.security}
        <!-- Loaded only for signed or encrypted mail (T-712). -->
        {#await import("./SecurityBanner.svelte") then { default: SecurityBanner }}
          {#if opened.security}<SecurityBanner security={opened.security} />{/if}
        {/await}
      {/if}
      {#if snoozedUntil !== null && open}
        <div class="notice" data-print-skip role="status">
          <span>{m.mail_snooze_until({ when: whenText(snoozedUntil) })}</span>
          <Button size="compact" onclick={() => open && void store.unsnooze(open.row)}>
            {m.mail_snooze_return()}
          </Button>
        </div>
      {/if}
      {#if imageNotice}
        <div class="notice" data-print-skip role="status">
          {#if imageNotice === "failed"}
            <span>{m.mail_images_failed({ reason: reasonText(remote?.error ?? "internal") })}</span>
          {:else if imageNotice === "partial"}
            <span>{m.mail_images_partial()}</span>
          {:else if imageNotice === "shown"}
            <span>{m.mail_images_shown()}</span>
          {:else if imageNotice === "encrypted"}
            <span>{m.mail_images_encrypted()}</span>
          {:else if imageNotice === "never"}
            <span>{m.mail_images_never()}</span>
          {:else if imageNotice === "unfetchable"}
            <span>{m.mail_images_unfetchable()}</span>
          {:else}
            <span>{m.mail_images_blocked()}</span>
          {/if}
          {#if canLoadImages}
            <Button size="compact" pending={remote?.state === "loading"} onclick={loadImages}>
              {m.mail_load_images()}
            </Button>
          {/if}
        </div>
      {/if}
      {#if opened.truncated}<p class="notice" role="status">{m.mail_truncated()}</p>{/if}
    </div>
  {/if}
{/snippet}

{#snippet content(row: MailRow, opened: MailBodyV1)}
  {@render notices(opened)}

  {#if invitationSources}
    <!-- Loaded only for messages that carry invitations; keyed so another message starts afresh. -->
    {#key row.key}
      {#await import("./InvitationList.svelte") then { default: InvitationList }}
        <InvitationList sources={invitationSources} />
      {/await}
    {/key}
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
      {@render quoteToggle(showQuoted, () => (showQuoted = !showQuoted))}
    {/if}
  {:else if segments}
    <div class="text">{@render textParts(segments)}</div>
    {#if quotedSegments}
      {@render quoteToggle(showQuoted, () => (showQuoted = !showQuoted))}
      {#if showQuoted}
        <div class="text quoted">{@render textParts(quotedSegments)}</div>
      {/if}
    {/if}
  {:else}
    <p class="empty">{m.mail_no_body()}</p>
  {/if}

  {#if links.length && rendered}
    <details class="links" data-print-skip bind:open={linksOpen}>
      <summary><Icon icon={Link01Icon} size={14} /> {m.mail_links_title()} ({links.length})</summary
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
    {#key row.key}
      <AttachmentList {store} {row} {attachments} />
    {/key}
  {/if}
{/snippet}

{#snippet openCard(row: MailRow, message: MailMessageV1)}
  <li class="card" data-open-card data-message-key={row.key} aria-current="true">
    <div class="head">
      {@render headParts(message, senderAddress(message), formatStamp(message.date))}
    </div>
    <div class="card-body">
      {@render recipients(message)}
      {#if open?.state === "loading"}
        <p class="note-body" role="status">{m.mail_loading()}</p>
      {:else if open?.state === "failed"}
        <div class="note-body" role="alert">
          <p>{m.mail_open_failed({ reason: reasonText(open.error ?? "internal") })}</p>
          <Button size="compact" onclick={() => void store.openRow(row)}>{m.mail_retry()}</Button>
        </div>
      {:else if body}
        {@render content(row, body)}
      {/if}
    </div>
  </li>
{/snippet}

<article
  class="pane"
  bind:this={pane}
  data-mail-reading
  aria-label={header?.subject || m.mail_no_subject()}
>
  {#if !open || !header}
    <p class="empty">{m.mail_select_message()}</p>
  {:else}
    <div class="column">
      <header class="subject">
        <h2>{header.subject || m.mail_no_subject()}</h2>
        {#if onpopout}<span data-print-skip
            ><IconButton
              icon={SquareArrowUpRightIcon}
              label={m.mail_pop_out()}
              onclick={onpopout}
            /></span
          >{/if}
      </header>

      <section
        class="conversation"
        aria-label={chain.length > 1 ? m.mail_thread_count({ count: chain.length }) : undefined}
      >
        <ol>
          {#each chain as row (row.key)}
            {#if row.key === open.row.key}
              {@render openCard(row, header)}
            {:else}
              {@render peekCard(row)}
            {/if}
          {/each}
        </ol>
      </section>
    </div>

    {#if target}
      <!-- A layer of no height over the end of the pane: the question about a
           link floats there and moves nothing (DEC-022). -->
      <div class="target-layer" data-print-skip>
        <div
          class="target"
          role="alertdialog"
          tabindex="-1"
          aria-label={m.mail_link_target()}
          onkeydown={onTargetKey}
        >
          <span class="label">{m.mail_link_target()}</span>
          <code class="url">{target}</code>
          {#if targetMismatch}<span class="warn">{m.mail_link_mismatch()}</span>{/if}
          <div class="target-actions">
            <Button variant="ghost" size="compact" bind:ref={targetCancel} onclick={dismissTarget}
              >{m.mail_settings_cancel()}</Button
            >
            <Button variant="primary" size="compact" onclick={openTarget}
              >{m.mail_link_open()}</Button
            >
          </div>
        </div>
      </div>
    {/if}
  {/if}
</article>

<style>
  .pane {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    block-size: 100%;
    min-block-size: 0;
    min-inline-size: 0;
    padding: 16px 16px 24px;
    overflow-y: auto;
    color: var(--color-text);

    /* The body growing past the pane brings a scroll bar; its room is kept
       from the start, so the cards never change width (DEC-022). */
    scrollbar-gutter: stable;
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

  /* The cards' own width decides their layout, in the pane or a narrow window. */
  .column {
    display: grid;
    gap: 12px;
    flex: none;
    min-inline-size: 0;
    container-type: inline-size;
  }

  .subject {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    min-inline-size: 0;
  }

  h2 {
    margin: 0;
    padding-block-start: 3px;
    font-size: var(--text-object-title);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }

  .conversation ol {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* One message. Every card has the same frame; the open one is drawn a step
     stronger. Opening a card adds its body under its header, which itself
     never moves. */
  .card {
    --avatar: 32px;
    --head-gap: 12px;
    --card-inline: 16px;

    min-inline-size: 0;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
    background: var(--color-fill);
  }

  .card[data-open-card] {
    border-color: var(--color-border-strong);
  }

  .head {
    display: grid;
    grid-template-areas:
      "avatar who when"
      "avatar sub sub";
    grid-template-columns: var(--avatar) minmax(0, 1fr) auto;
    align-items: center;
    gap: 1px var(--head-gap);
    inline-size: 100%;
    padding: 12px var(--card-inline);
    border: 0;
    border-radius: calc(var(--radius-card) - 1px);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-body);
    line-height: 1.4;
    text-align: start;
  }

  button.head {
    cursor: pointer;
    transition: background-color var(--motion-instant) var(--ease-smooth);
  }

  button.head:hover {
    background: var(--color-fill-hover);
  }

  button.head:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .card[data-expanded] > .head {
    border-end-start-radius: 0;
    border-end-end-radius: 0;
  }

  .avatar {
    display: grid;
    grid-area: avatar;
    place-items: center;
    inline-size: var(--avatar);
    block-size: var(--avatar);
    border-radius: var(--radius-capsule);
    background: linear-gradient(180deg, var(--hue-top), var(--hue-bottom));
    box-shadow: inset 0 0 0 0.5px var(--avatar-rim);
    color: var(--avatar-ink);
    font-size: calc(var(--avatar) * 0.38);
    font-weight: 600;
    letter-spacing: 0.01em;
    line-height: 1;
    user-select: none;
  }

  .who {
    grid-area: who;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .when {
    grid-area: when;
    color: var(--color-muted);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  /* The snippet of a folded card, the sender's address of an open one: one
     line either way, so a card keeps its header height when it opens. */
  .sub {
    grid-area: sub;
    min-block-size: 1.4em;
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-label);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card-body {
    display: grid;
    gap: 12px;
    min-inline-size: 0;
    padding: 0 var(--card-inline) var(--card-inline);
    animation: card-open var(--motion-base) var(--ease-out);
  }

  /* The open message is there from the first frame; only a card opened in
     place fades in, by opacity and a small shift of its own content. Reduced
     motion collapses it (styles/axes/motion.css). */
  .card[data-open-card] > .card-body {
    animation: none;
  }

  @keyframes card-open {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }

  /* To and Cc line up with the sender's name, right below the header. They
     never reach into it, so its focus ring never crosses them. */
  .recipients {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 2px 8px;
    margin: 0 0 0 calc(var(--avatar) + var(--head-gap));
    font-size: var(--text-label);
    line-height: 1.5;
  }

  .notices {
    display: grid;
    gap: 6px;
  }

  /* One height whether or not the notice holds a button, so its words can
     change after "Load images" and nothing moves. */
  .notice {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 12px;
    min-block-size: calc(var(--control-height) + 8px);
    margin: 0;
    padding: 4px 6px 4px 12px;
    border-radius: var(--radius-row);
    background: var(--color-fill);
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .notice > span {
    flex: 1 1 12em;
    min-inline-size: 0;
  }

  .card-body .notices :global(.security) {
    padding: 8px 12px;
    border: 0;
    border-radius: var(--radius-row);
  }

  /* The message's own HTML on its own sheet, as tall as its content: the
     pane scrolls, never the sheet. Only a layout wider than the card scrolls
     sideways inside it. */
  .html {
    display: block;
    inline-size: 100%;
    min-inline-size: 0;
    overflow: auto hidden;
    border-radius: var(--radius-row);
    box-shadow: 0 0 0 1px var(--color-border);
  }

  /* Plain text reads in the interface face at the body size. pre-wrap keeps
     the message's own line breaks and spacing. */
  .text {
    margin: 0;
    font-family: var(--font-sans);
    font-size: var(--text-body);
    font-weight: 400;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .text.quoted {
    color: var(--color-muted);
  }

  .card-body :global(.quote-toggle) {
    justify-self: start;
  }

  .note-body {
    display: grid;
    justify-items: start;
    gap: 8px;
    min-block-size: 40px;
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-body);
  }

  .note-body p {
    margin: 0;
  }

  .card .empty {
    place-items: start;
    flex: none;
    padding: 0;
    text-align: start;
  }

  .bad {
    color: var(--color-danger);
  }

  .card-actions {
    display: flex;
    justify-content: flex-start;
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

  .links {
    font-size: var(--text-label);
  }

  .links summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: var(--radius-inset);
    color: var(--color-muted);
    cursor: pointer;
  }

  .link:focus-visible,
  .links summary:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }

  .links ul {
    display: grid;
    gap: 4px;
    margin: 8px 0 0;
    padding: 0 0 0 20px;
    list-style: none;
  }

  .target-layer {
    position: sticky;
    inset-block-end: 0;
    z-index: 2;
    flex: none;
    block-size: 0;
    margin-block-start: auto;
  }

  .target {
    position: absolute;
    inset-block-end: 0;
    inset-inline: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 12px;
    padding: 12px 14px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
    background: var(--color-raised);
    box-shadow: var(--shadow-popover);
    font-size: var(--text-label);
  }

  .target .label {
    flex: 1 1 auto;
    color: var(--color-muted);
  }

  .target .warn {
    flex: 1 1 100%;
    order: 4;
    color: var(--color-warning);
  }

  .target-actions {
    display: flex;
    gap: 8px;
    order: 5;
    margin-inline-start: auto;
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

  /* A narrow pane or pop-out window: the same cards with less margin, and
     the recipients under the avatar instead of beside it. */
  @container (inline-size <= 520px) {
    .card {
      --avatar: 28px;
      --head-gap: 10px;
      --card-inline: 12px;
    }

    .recipients {
      margin-inline-start: 0;
    }
  }

  @media (forced-colors: active) {
    .card {
      border-color: CanvasText;
    }

    .avatar {
      background: Canvas;
      color: CanvasText;
      outline: 1px solid CanvasText;
    }
  }
</style>
