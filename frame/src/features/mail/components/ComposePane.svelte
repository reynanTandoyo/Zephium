<!--
  Writing a message: new, reply, reply all or forward. Plain text, rich
  text or Markdown (T-698; the last choice is kept for the next message), a From
  picker over every account, attachments from the file picker, a pasted
  image, or files dropped on the pane (T-704), listed above the text. Sent is
  shown only after the server accepted the message. Send waits the undo window
  (setting mail.undo_send) with Undo and Send now; Send later stores the
  message to go out at a chosen time (T-706). The lock menu signs or
  encrypts the message with OpenPGP or S/MIME when GnuPG is installed (T-712),
  and says which keys are missing before Send.
-->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import Attachment01Icon from "@hugeicons/core-free-icons/Attachment01Icon";
  import Cancel01Icon from "@hugeicons/core-free-icons/Cancel01Icon";
  import SquareArrowUpRightIcon from "@hugeicons/core-free-icons/SquareArrowUpRightIcon";
  import Clock01Icon from "@hugeicons/core-free-icons/Clock01Icon";
  import { preferences } from "$domain/preferences";
  import { remembered } from "$domain/remembered";
  import { loadCryptoTools, signatureText } from "$domain/mail";
  import type { MailCryptoToolsV1 } from "$shared/ipc/bindings";
  import type { ComposeFormat, ComposeSession, MailStore } from "$domain/mail";
  import * as m from "$shared/i18n/messages";
  import { isComposing } from "$shared/lib/keyboard";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import { dateFieldProps, formatDateTime, timeFieldProps } from "$domain/time";
  // Send later's day and time fields load on first use (bundle budget).
  const loadWhenFields = () =>
    Promise.all([import("$shared/ui/DateField"), import("$shared/ui/TimeField")]);
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import Menu, { type MenuEntry } from "$shared/ui/Menu";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import Select from "$shared/ui/Select";
  import TextArea from "$shared/ui/TextArea";
  import { laterChoices, localInputValue } from "../lib/send-later";
  import { formatSize, reasonText } from "../lib/text";
  import AddressField from "./AddressField.svelte";

  let {
    store,
    compose,
    onclose,
    ondiscard,
    onpopout,
  }: {
    store: MailStore;
    compose: ComposeSession;
    /** Closes the pane; unsaved text is stored in Drafts first. */
    onclose: () => void;
    /** Throws the message away, with its copy in Drafts. */
    ondiscard: () => void;
    /** Moves the message to a window of its own (T-714); absent in that window. */
    onpopout?: () => void;
  } = $props();

  let showCc = $state(false);
  let showBcc = $state(false);
  let ccBox: HTMLDivElement | undefined = $state();
  let bccBox: HTMLDivElement | undefined = $state();
  let confirming = $state(false);
  let picker: HTMLInputElement | undefined = $state();

  const accounts = $derived(
    store.accounts.map((account) => ({
      value: account.id,
      label: `${account.display_name} <${account.email}>`,
    })),
  );
  const FORMAT_KEY = "zephium.mail.compose-format.v1";
  const formats = $derived([
    { value: "plain", label: m.mail_compose_format_plain() },
    { value: "rich", label: m.mail_compose_format_rich() },
    { value: "markdown", label: m.mail_compose_format_markdown() },
  ]);
  /** Where the rich editor starts: the plain or Markdown text, as editor HTML. */
  let richStart = $state("<p></p>");

  /**
   * Switches how the body is written. Plain and Markdown text become the rich
   * editor's content; the rich document comes back as its Markdown (the text
   * part it already keeps), so nothing written is lost either way.
   */
  async function setFormat(next: ComposeFormat, remember = true) {
    const from = compose.format;
    if (next === from) return;
    if (next === "rich") {
      const [{ plainToHtml, renderMarkdown }, { signatureBlock, signatureHtml }] =
        await Promise.all([import("../lib/rich/markdown"), import("../lib/rich/signature")]);
      const convert = from === "markdown" ? renderMarkdown : (text: string) => plainToHtml(text);
      // The signature becomes its own block, drawn as written (T-699).
      const account = store.accounts.find((a) => a.id === compose.account);
      const signature = account ? signatureText(account).trim() : "";
      const block = `\n-- \n${signature}\n`;
      const at = signature ? compose.text.indexOf(block) : -1;
      if (account && at >= 0) {
        const after = compose.text.slice(at + block.length);
        richStart =
          convert(compose.text.slice(0, at)) +
          signatureBlock(signatureHtml(account), signature) +
          (after.trim() ? convert(after) : "");
      } else {
        richStart = convert(compose.text);
      }
    }
    compose.format = next;
    if (next === "plain") compose.html = null;
    if (remember) {
      // Remembered across restarts in the native ui.remembered setting (T-936).
      startFormatSettled = true;
      remembered.set(FORMAT_KEY, next);
      compose.edited();
    }
  }

  /** The format the last message was written in, read once when the pane opens. */
  function keptFormat(): ComposeFormat | null {
    const kept = remembered.get(FORMAT_KEY);
    if (kept) return kept === "rich" || kept === "markdown" ? kept : null;
    // Nothing chosen yet: a new message starts with formatting (T-1221). An
    // answer and a stored draft keep the format they come with.
    return remembered.ready() && compose.isNew ? "rich" : null;
  }
  // The remembered values may still be loading: the kept format is applied
  // once, when it arrives, unless the person has picked a format meanwhile.
  const openingFormat = untrack(() => compose.format);
  let startFormatSettled = false;
  $effect(() => {
    const startFormat = keptFormat();
    if (startFormatSettled || !startFormat) return;
    startFormatSettled = true;
    untrack(() => {
      if (compose.format === openingFormat) void setFormat(startFormat, false);
    });
  });

  const ccShown = $derived(showCc || compose.cc.length > 0);
  const bccShown = $derived(showBcc || compose.bcc.length > 0);

  /** Shows the Cc or Bcc row and puts the caret in it (T-697). */
  async function reveal(which: "cc" | "bcc") {
    if (which === "cc") showCc = true;
    else showBcc = true;
    await tick();
    (which === "cc" ? ccBox : bccBox)?.querySelector<HTMLInputElement>("input")?.focus();
  }

  function close() {
    // A message waiting out its undo window goes now: closing is not Undo.
    if (compose.state === "waiting") onclose();
    else if (compose.dirty && !compose.done) confirming = true;
    else onclose();
  }

  function send() {
    void compose.send({ undoSeconds: Number(preferences.value("mail.undo_send")) || 0 });
  }

  // Send later (T-706): a few usual times, or one the person picks.
  let picking = $state(false);
  let pickedDay = $state("");
  let pickedClock = $state("");
  const later = $derived(laterChoices(new Date()));
  const laterEntries = $derived<MenuEntry[]>([
    ...later.map((choice): MenuEntry => ({
      kind: "item",
      id: choice.id,
      label: choice.label,
      description: choice.when,
    })),
    { kind: "separator" },
    { kind: "item", id: "pick", label: m.mail_send_later_pick() },
  ]);
  const whenScheduled = $derived(
    compose.scheduledAt === null ? "" : formatDateTime(new Date(compose.scheduledAt * 1000)),
  );

  function chooseLater(id: string) {
    if (id === "pick") {
      const soon = new Date(Date.now() + 60 * 60 * 1000);
      const picked = localInputValue(soon);
      pickedDay = picked.slice(0, 10);
      pickedClock = picked.slice(11, 16);
      picking = true;
      return;
    }
    const choice = later.find((candidate) => candidate.id === id);
    if (choice) void compose.schedule(choice.at);
  }

  function schedulePicked() {
    const at = new Date(`${pickedDay}T${pickedClock}`);
    if (Number.isNaN(at.getTime()) || at.getTime() < Date.now()) {
      compose.problem = "send_later_past";
      return;
    }
    picking = false;
    void compose.schedule(at);
  }

  async function attach(files: FileList | null) {
    if (!files) return;
    for (const file of files) await compose.attach(file);
    if (picker) picker.value = "";
  }

  let root: HTMLElement | undefined = $state();

  /** A pasted screenshot or copied file becomes an attachment; text pastes as text. */
  function pasted(event: ClipboardEvent) {
    const data = event.clipboardData;
    if (!data || compose.busy || data.getData("text/plain")) return;
    const files = [...data.files].slice(0, MAX_DROPPED);
    if (!files.length) return;
    event.preventDefault();
    void (async () => {
      for (const file of files) {
        // A screenshot arrives as "image.png"; name it so the list tells pastes apart.
        const generic = !file.name || /^image\.\w+$/u.test(file.name);
        const extension = file.type.startsWith("image/") ? file.type.slice(6) : "bin";
        await compose.attach(file, generic ? m.mail_compose_pasted_name({ extension }) : undefined);
      }
    })();
  }

  // Files dropped on the window arrive as their paths with the drop point; only
  // a drop over this pane attaches them (Rust reads only the dropped paths).
  const MAX_DROPPED = 8;
  $effect(() => {
    const dropped = (event: Event) => {
      const detail = (event as CustomEvent<{ paths?: unknown; x?: unknown; y?: unknown }>).detail;
      if (!root || compose.busy || compose.state === "sent") return;
      if (typeof detail?.x !== "number" || typeof detail.y !== "number") return;
      const box = root.getBoundingClientRect();
      const inside =
        detail.x >= box.left &&
        detail.x <= box.right &&
        detail.y >= box.top &&
        detail.y <= box.bottom;
      if (!inside || !Array.isArray(detail.paths)) return;
      const paths = detail.paths
        .filter((path): path is string => typeof path === "string")
        .slice(0, MAX_DROPPED);
      void (async () => {
        for (const path of paths) await compose.attachDropped(path);
      })();
    };
    window.addEventListener("zephium:work-paths-dropped", dropped);
    return () => window.removeEventListener("zephium:work-paths-dropped", dropped);
  });

  // Signing and encrypting (T-712): offered only for the tools GnuPG has here.
  let tools = $state<MailCryptoToolsV1 | null>(null);
  $effect(() => {
    let live = true;
    void loadCryptoTools().then((found) => {
      if (live) tools = found;
    });
    return () => {
      live = false;
    };
  });
  // The key check follows the recipients and the From account, a moment after typing stops.
  $effect(() => {
    void [compose.protection, compose.account, compose.to, compose.cc, compose.bcc];
    if (compose.protection === null) return;
    const timer = setTimeout(() => void compose.checkKeys(), 400);
    return () => clearTimeout(timer);
  });
  const keyText = $derived.by(() => {
    const status = compose.keyStatus;
    if (compose.protection === null || status === null) return null;
    if (!status.available) return m.mail_crypto_no_tool();
    const lines: string[] = [];
    if (!status.own) lines.push(m.mail_crypto_own_missing());
    if (status.missing.length) {
      lines.push(m.mail_crypto_missing({ list: status.missing.slice(0, 10).join(", ") }));
    }
    return lines.length ? lines.join(" ") : null;
  });

  const problemText = $derived.by(() => {
    switch (compose.problem) {
      case "no_recipient":
        return m.mail_problem_no_recipient();
      case "invalid_address":
        return m.mail_problem_invalid_address({ list: compose.invalid.join(", ") });
      case "too_many":
        return m.mail_problem_too_many();
      case "too_large":
        return m.mail_problem_too_large();
      case "attachment_too_large":
        return m.mail_problem_attachment_too_large();
      case "send_later_past":
        return m.mail_send_later_past();
      default:
        return null;
    }
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  bind:this={root}
  class="compose"
  aria-label={m.mail_compose_title()}
  onkeydown={(event) => {
    if (event.key === "Escape" && !confirming && !isComposing(event)) {
      event.stopPropagation();
      close();
    } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      send();
    } else if (event.key === "Enter" && event.target instanceof HTMLInputElement) {
      // Enter in a one-line field (To, Cc, Bcc, Subject, the Send later
      // day and time) must not send the message the way a form's implicit
      // submit would; only Send or Ctrl+Enter sends.
      event.preventDefault();
    }
  }}
>
  <header>
    <h2>{m.mail_compose_title()}</h2>
    <span class="head-actions">
      {#if onpopout}<IconButton
          icon={SquareArrowUpRightIcon}
          label={m.mail_pop_out()}
          disabled={!compose.movable}
          onclick={onpopout}
        />{/if}
      <IconButton icon={Cancel01Icon} label={m.mail_compose_close()} onclick={close} />
    </span>
  </header>

  {#if compose.state === "sent"}
    <div class="done" role="status">
      <p>{m.mail_compose_sent()}</p>
      {#if !compose.savedCopy}<p class="muted">{m.mail_compose_no_sent_copy()}</p>{/if}
      <Button variant="primary" onclick={onclose}>{m.mail_compose_close()}</Button>
    </div>
  {:else if compose.state === "scheduled"}
    <div class="done" role="status">
      <p>{m.mail_send_later_done({ when: whenScheduled })}</p>
      <p class="muted">{m.mail_send_later_done_hint()}</p>
      <Button variant="primary" onclick={onclose}>{m.mail_compose_close()}</Button>
    </div>
  {:else}
    <form
      onpaste={pasted}
      onsubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      <div class="headers">
        {#if accounts.length > 1}
          <div class="hdr-row">
            <Select
              label={m.mail_compose_from()}
              options={accounts}
              value={compose.account}
              onchange={(id) => compose.setAccount(id)}
              disabled={compose.busy}
            />
          </div>
        {/if}
        <div class="hdr-row to-row">
          <div class="to-input">
            <AddressField
              label={m.mail_compose_to()}
              bind:value={compose.to}
              oninput={() => compose.edited()}
              disabled={compose.busy}
            />
          </div>
          {#if !ccShown}
            <Button
              variant="ghost"
              size="compact"
              aria-label={m.mail_compose_add_cc()}
              onclick={() => void reveal("cc")}>{m.mail_compose_cc()}</Button
            >
          {/if}
          {#if !bccShown}
            <Button
              variant="ghost"
              size="compact"
              aria-label={m.mail_compose_add_bcc()}
              onclick={() => void reveal("bcc")}>{m.mail_compose_bcc()}</Button
            >
          {/if}
        </div>
        {#if ccShown}
          <div class="hdr-row" bind:this={ccBox}>
            <AddressField
              label={m.mail_compose_cc()}
              bind:value={compose.cc}
              oninput={() => compose.edited()}
              disabled={compose.busy}
            />
          </div>
        {/if}
        {#if bccShown}
          <div class="hdr-row" bind:this={bccBox}>
            <AddressField
              label={m.mail_compose_bcc()}
              bind:value={compose.bcc}
              oninput={() => compose.edited()}
              disabled={compose.busy}
            />
          </div>
        {/if}
        <div class="hdr-row">
          <Field
            label={m.mail_compose_subject()}
            bind:value={compose.subject}
            oninput={() => compose.edited()}
            disabled={compose.busy}
          />
        </div>
      </div>
      {#if compose.attachments.length}
        <ul class="files" aria-label={m.mail_attachments()}>
          {#each compose.attachments as attachment, at (at)}
            <li>
              <Icon icon={Attachment01Icon} size={14} />
              <span class="name">{attachment.filename}</span>
              <span class="size">{formatSize(attachment.size)}</span>
              <IconButton
                icon={Cancel01Icon}
                label={m.mail_compose_remove_attachment({ name: attachment.filename })}
                onclick={() => compose.detach(at)}
              />
            </li>
          {/each}
        </ul>
      {/if}
      <div class="format">
        <SegmentedControl
          label={m.mail_compose_format()}
          size="compact"
          options={formats}
          value={compose.format}
          disabled={compose.busy}
          onchange={(value) => void setFormat(value as ComposeFormat)}
        />
        <span class="lock-slot">
          {#if tools?.openpgp || tools?.smime}
            <!-- Loaded only where GnuPG is installed (T-712). -->
            {#await import("./ComposeLock.svelte") then { default: ComposeLock }}
              {#if tools}<ComposeLock {compose} {tools} />{/if}
            {/await}
          {/if}
        </span>
      </div>
      <div class="editor">
        {#if compose.format === "rich"}
          {#await import("./RichEditor.svelte") then { default: RichEditor }}
            <RichEditor
              {compose}
              accounts={store.accounts}
              initial={richStart}
              disabled={compose.busy}
            />
          {/await}
        {:else if compose.format === "markdown"}
          {#await import("./MarkdownEditor.svelte") then { default: MarkdownEditor }}
            <MarkdownEditor {compose} disabled={compose.busy} />
          {/await}
        {:else}
          <TextArea
            label={m.mail_compose_body()}
            rows={14}
            bind:value={compose.text}
            oninput={() => compose.edited()}
            disabled={compose.busy}
          />
        {/if}
      </div>

      <div class="status" aria-live="polite">
        {#if problemText}<p class="bad" role="alert">{problemText}</p>{/if}
        {#if keyText}<p class="bad" data-testid="mail-key-status">{keyText}</p>{/if}
        {#if compose.state === "failed" && compose.failure}
          <p class="bad" role="alert">
            {compose.failedSave
              ? m.mail_save_failed({ reason: reasonText(compose.failure) })
              : compose.unknownOutcome
                ? m.mail_send_unknown()
                : m.mail_send_failed({ reason: reasonText(compose.failure) })}
          </p>
        {/if}
        {#if compose.saved && compose.state === "editing"}<p class="muted">
            {m.mail_compose_saved()}
          </p>{/if}
        {#if compose.autosaveFailed && !compose.saved}<p class="muted" role="status">
            {m.mail_compose_autosave_failed()}
          </p>{/if}
      </div>

      {#if compose.state === "waiting"}
        <div class="waiting" role="status">
          <span>{m.mail_undo_send_waiting({ seconds: compose.waitLeft })}</span>
          <Button variant="primary" onclick={() => compose.undoSend()}
            >{m.mail_undo_send_undo()}</Button
          >
          <Button variant="ghost" onclick={() => void compose.sendNow()}
            >{m.mail_undo_send_now()}</Button
          >
        </div>
      {/if}
      {#if picking}
        <!-- The day and time fields load on first use, and the row shows whole. -->
        {#await loadWhenFields() then [{ default: DateField }, { default: TimeField }]}<div
            class="pick"
          >
            <span class="when">{m.mail_send_later_when()}</span>
            <DateField
              label={m.mail_send_later_day()}
              labelHidden
              {...dateFieldProps()}
              bind:value={pickedDay}
              required
            />
            <TimeField
              label={m.mail_send_later_time()}
              labelHidden
              {...timeFieldProps()}
              bind:value={pickedClock}
              required
            />
            <Button variant="primary" disabled={!pickedDay || !pickedClock} onclick={schedulePicked}
              >{m.mail_send_later_schedule()}</Button
            >
            <Button variant="ghost" onclick={() => (picking = false)}
              >{m.mail_folder_prompt_cancel()}</Button
            >
          </div>{/await}
      {/if}
      <div class="bar">
        <span class="send">
          <Button
            variant="primary"
            type="submit"
            pending={compose.state === "sending"}
            disabled={compose.busy}
          >
            {compose.state === "sending" ? m.mail_compose_sending() : m.mail_compose_send()}
          </Button>
          <Menu
            label={m.mail_send_later()}
            entries={laterEntries}
            triggerClass="send-later"
            onselect={chooseLater}
          >
            {#snippet trigger()}<Icon icon={Clock01Icon} size={16} />{/snippet}
          </Menu>
        </span>
        <Button
          pending={compose.state === "saving"}
          disabled={compose.busy}
          onclick={() => void compose.saveDraft()}
        >
          {compose.state === "saving" ? m.mail_compose_saving() : m.mail_compose_save()}
        </Button>
        <Button variant="ghost" disabled={compose.busy} onclick={() => picker?.click()}>
          {m.mail_compose_attach()}
        </Button>
        <input
          bind:this={picker}
          class="picker"
          type="file"
          multiple
          tabindex="-1"
          aria-hidden="true"
          onchange={(event) => void attach(event.currentTarget.files)}
        />
      </div>
    </form>
  {/if}

  {#if confirming}
    <div class="confirm" role="alertdialog" aria-labelledby="mail-discard-title">
      <p id="mail-discard-title">{m.mail_compose_discard_title()}</p>
      <div class="bar">
        <Button variant="danger" onclick={ondiscard}>{m.mail_compose_discard()}</Button>
        <Button onclick={onclose}>{m.mail_compose_save()}</Button>
        <Button variant="ghost" onclick={() => (confirming = false)}>{m.mail_compose_keep()}</Button
        >
      </div>
    </div>
  {/if}
</section>

<style>
  .compose {
    position: relative;
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    min-inline-size: 0;
    overflow-y: auto;
    color: var(--color-text);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 20px;
    border-block-end: 1px solid var(--color-border);
  }

  .head-actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  h2 {
    margin: 0;
    font-size: var(--text-page-title);
    font-weight: 600;
  }

  form {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    min-block-size: 0;
    padding: 14px 20px 18px;
  }

  .headers {
    display: grid;
    gap: 8px;
    padding-block-end: 10px;
    border-block-end: 1px solid var(--color-border);
  }

  .hdr-row {
    min-inline-size: 0;
  }

  .to-row {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }

  .to-input {
    flex: 1;
    min-inline-size: 0;
  }

  .format {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
  }

  /* The lock keeps its place whether or not GnuPG is found. */
  .lock-slot {
    display: inline-flex;
    flex: none;
    justify-content: flex-end;
    min-inline-size: 28px;
  }

  .editor {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 200px;
  }

  .editor :global(.ui-field),
  .editor :global(.ui-input-wrap) {
    flex: 1;
    display: flex;
    flex-direction: column;
  }

  .editor :global(textarea) {
    flex: 1;
    min-block-size: 220px;
    font-family: inherit;
    line-height: 1.55;
    padding: 12px 14px;
    resize: none;
  }

  .files {
    display: grid;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-label);
  }

  .files li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .size,
  .muted {
    color: var(--color-faint);
    font-size: var(--text-label);
  }

  .status p {
    margin: 0;
  }

  .bad {
    color: var(--color-danger);
    font-size: var(--text-body);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .send {
    display: inline-flex;
    gap: 4px;
    align-items: center;
  }

  .waiting,
  .pick {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    padding: 8px 12px;
    border-radius: var(--radius-control);
    background: var(--color-field);
  }

  .waiting span {
    font-variant-numeric: tabular-nums;
  }

  .pick .when {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .pick :global(.date-field) {
    inline-size: 140px;
  }

  .pick :global(.time-field) {
    inline-size: 112px;
  }

  .picker {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    opacity: 0;
    pointer-events: none;
  }

  .done {
    display: grid;
    justify-items: start;
    gap: 12px;
    padding: 24px 20px;
  }

  .done p {
    margin: 0;
  }

  .confirm {
    position: absolute;
    inset-block-start: 56px;
    inset-inline: 20px;
    display: grid;
    gap: 12px;
    padding: 16px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-card);
    background: var(--color-raised);
  }

  .confirm p {
    margin: 0;
    font-weight: 550;
  }
</style>
