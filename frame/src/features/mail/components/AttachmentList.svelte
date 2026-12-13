<!--
  The files of one message (T-708, T-799) as a grid of equal chips. Every chip
  has the same columns, a kind tile, the name over its size, then Preview and
  Save, so names of any length never push a button out of line; the line under
  the name says "Saved" in place of the size, so nothing moves either.
  Previews (images and PDFs up to 10 MiB) read the bytes once per click and
  keep nothing; the backend decides the kind from the bytes. Keyed by its
  message in the parent, so another message starts afresh.
-->
<script lang="ts">
  import Cancel01Icon from "@hugeicons/core-free-icons/Cancel01Icon";
  import File01Icon from "@hugeicons/core-free-icons/File01Icon";
  import Image01Icon from "@hugeicons/core-free-icons/Image01Icon";
  import Pdf01Icon from "@hugeicons/core-free-icons/Pdf01Icon";
  import type { MailRow, MailStore } from "$domain/mail";
  import { loadPdfPreview } from "$features/pdf";
  import type { MailAttachmentV1, MailSaveAllV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import { formatSize } from "../lib/text";

  let {
    store,
    row,
    attachments,
  }: { store: MailStore; row: MailRow; attachments: readonly MailAttachmentV1[] } = $props();

  type Preview = { part: number; name: string } & (
    | { state: "loading" }
    | { state: "image"; src: string }
    | { state: "pdf"; bytes: Uint8Array }
    | { state: "failed" }
  );
  let preview = $state.raw<Preview | null>(null);
  let saved = $state<Record<number, "saved" | "failed">>({});
  let savedAll = $state<MailSaveAllV1 | "failed" | null>(null);
  const PREVIEW_LIMIT = 10 * 1024 * 1024;

  const nameOf = (attachment: MailAttachmentV1) =>
    attachment.filename || m.mail_attachment_unnamed();

  function kind(attachment: MailAttachmentV1): "image" | "pdf" | "file" {
    const type = attachment.content_type.toLowerCase();
    if (type.startsWith("image/") || /\.(png|jpe?g|gif|webp|bmp)$/iu.test(attachment.filename))
      return "image";
    if (type === "application/pdf" || /\.pdf$/iu.test(attachment.filename)) return "pdf";
    return "file";
  }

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
    if (preview?.part === attachment.part) {
      preview = null;
      return;
    }
    const part = attachment.part;
    const name = nameOf(attachment);
    preview = { part, name, state: "loading" };
    const outcome = await store.attachmentPreview(row, part);
    if (preview?.part !== part) return;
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
    const outcome = await store.saveAttachments(
      row,
      attachments.map((attachment) => attachment.part),
    );
    savedAll = outcome === null ? "failed" : outcome.outcome === "cancelled" ? null : outcome;
  }

  async function save(part: number) {
    const outcome = await store.saveAttachment(row, part);
    if (outcome === "saved") saved = { ...saved, [part]: "saved" };
    else if (outcome === null) saved = { ...saved, [part]: "failed" };
  }
</script>

<section class="attachments" aria-label={m.mail_attachments()}>
  <div class="head">
    <h3>{m.mail_attachments()} <span class="count">{attachments.length}</span></h3>
    <div class="head-end">
      {#if savedAll === "failed"}
        <span class="bad" role="status">{m.mail_attachment_failed()}</span>
      {:else if savedAll && savedAll.failed > 0}
        <span class="bad" role="status"
          >{m.mail_attachments_saved_some({ count: savedAll.saved, failed: savedAll.failed })}</span
        >
      {:else if savedAll}
        <span class="ok" role="status"
          >{m.mail_attachments_saved_count({ count: savedAll.saved })}</span
        >
      {/if}
      {#if attachments.length > 1}
        <Button
          size="compact"
          variant="ghost"
          aria-label={m.mail_attachments_save_all_label({ count: attachments.length })}
          onclick={() => void saveAll()}>{m.mail_attachments_save_all()}</Button
        >
      {/if}
    </div>
  </div>
  <ul class="chips">
    {#each attachments as attachment (attachment.part)}
      {@const sort = kind(attachment)}
      <li class="chip" data-kind={sort}>
        <span class="tile" aria-hidden="true">
          <Icon
            icon={sort === "image" ? Image01Icon : sort === "pdf" ? Pdf01Icon : File01Icon}
            size={16}
          />
        </span>
        <span class="meta">
          <span class="file" title={nameOf(attachment)}>{nameOf(attachment)}</span>
          {#if saved[attachment.part] === "saved"}
            <span class="sub ok" role="status">{m.mail_attachment_saved()}</span>
          {:else if saved[attachment.part] === "failed"}
            <span class="sub bad" role="status">{m.mail_attachment_failed()}</span>
          {:else}
            <span class="sub size">{formatSize(attachment.size)}</span>
          {/if}
        </span>
        <span class="actions">
          {#if previewable(attachment)}
            <Button
              size="compact"
              variant="ghost"
              aria-label={m.mail_preview_label({ name: nameOf(attachment) })}
              aria-expanded={preview?.part === attachment.part}
              onclick={() => void togglePreview(attachment)}>{m.mail_preview()}</Button
            >
          {/if}
          <Button
            size="compact"
            aria-label={m.mail_attachment_save({ name: attachment.filename })}
            onclick={() => void save(attachment.part)}>{m.mail_save()}</Button
          >
        </span>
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

<style>
  .attachments {
    display: grid;
    gap: 8px;
    font-size: var(--text-label);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-block-size: 28px;
  }

  h3 {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 600;
  }

  .count {
    min-inline-size: 18px;
    padding: 0 6px;
    border-radius: var(--radius-capsule);
    background: var(--color-fill);
    color: var(--color-muted);
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
    line-height: 18px;
    text-align: center;
  }

  /* Save all stays at the right edge; its answer appears beside it, not under it. */
  .head-end {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    min-inline-size: 0;
    margin-inline-start: auto;
  }

  .head-end span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Equal columns: every chip is as wide as its neighbours, so the parts line up. */
  .chips {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .chip {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    min-inline-size: 0;
    padding: 8px 8px 8px 10px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-row);
    background: var(--color-surface);
  }

  .tile {
    display: grid;
    place-items: center;
    inline-size: 32px;
    block-size: 32px;
    border-radius: var(--radius-inset);
    background: var(--color-fill);
    color: var(--color-muted);
  }

  .chip[data-kind="pdf"] .tile {
    color: var(--color-danger);
  }

  .chip[data-kind="image"] .tile {
    color: var(--color-accent);
  }

  .meta {
    display: grid;
    min-inline-size: 0;
    line-height: 1.35;
  }

  .file {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .size {
    color: var(--color-faint);
    font-variant-numeric: tabular-nums;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .preview {
    display: grid;
    gap: 6px;
    padding: 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-row);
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

  .ok {
    color: var(--color-muted);
  }

  .bad {
    color: var(--color-danger);
  }

  @media (forced-colors: active) {
    .chip {
      border-color: CanvasText;
    }
  }
</style>
