<!--
  The Markdown body of a message (T-698): the source stays the plain-text
  part (`compose.text`) and its rendering is the HTML part (`compose.html`).
  The toolbar wraps the selection in Markdown; Preview shows the rendering,
  which is built from parsed tokens with all text escaped.
-->
<script lang="ts">
  import { tick } from "svelte";
  import TextBoldIcon from "@hugeicons/core-free-icons/TextBoldIcon";
  import TextItalicIcon from "@hugeicons/core-free-icons/TextItalicIcon";
  import TextUnderlineIcon from "@hugeicons/core-free-icons/TextUnderlineIcon";
  import TextStrikethroughIcon from "@hugeicons/core-free-icons/TextStrikethroughIcon";
  import Heading02Icon from "@hugeicons/core-free-icons/Heading02Icon";
  import HighlighterIcon from "@hugeicons/core-free-icons/HighlighterIcon";
  import LeftToRightListBulletIcon from "@hugeicons/core-free-icons/LeftToRightListBulletIcon";
  import LeftToRightListNumberIcon from "@hugeicons/core-free-icons/LeftToRightListNumberIcon";
  import QuoteDownIcon from "@hugeicons/core-free-icons/QuoteDownIcon";
  import Link01Icon from "@hugeicons/core-free-icons/Link01Icon";
  import CodeIcon from "@hugeicons/core-free-icons/CodeIcon";
  import SourceCodeIcon from "@hugeicons/core-free-icons/SourceCodeIcon";
  import SquareRootSquareIcon from "@hugeicons/core-free-icons/SquareRootSquareIcon";
  import ViewIcon from "@hugeicons/core-free-icons/ViewIcon";
  import type { ComposeSession } from "$domain/mail";
  import * as m from "$shared/i18n/messages";
  import IconButton from "$shared/ui/IconButton";
  import TextArea from "$shared/ui/TextArea";
  import { outgoingHtml, renderMarkdown } from "../lib/rich/markdown";

  let { compose, disabled = false }: { compose: ComposeSession; disabled?: boolean } = $props();

  let box = $state<HTMLDivElement | null>(null);
  let preview = $state(false);
  const rendered = $derived(renderMarkdown(compose.text));

  $effect(() => {
    compose.html = outgoingHtml(rendered);
  });

  const area = () => box?.querySelector("textarea") ?? null;

  /** Puts `before` and `after` around the selection, or around `fallback`. */
  async function wrap(before: string, after = before, fallback = "") {
    const field = area();
    if (!field) return;
    const { selectionStart: from, selectionEnd: to, value } = field;
    const inner = value.slice(from, to) || fallback;
    compose.text = value.slice(0, from) + before + inner + after + value.slice(to);
    compose.edited();
    await tick();
    field.focus();
    field.setSelectionRange(from + before.length, from + before.length + inner.length);
  }

  /** Starts each selected line with `prefix` (`1. ` counts up). */
  async function lines(prefix: string) {
    const field = area();
    if (!field) return;
    const { selectionStart: from, selectionEnd: to, value } = field;
    const start = value.lastIndexOf("\n", from - 1) + 1;
    const end = to;
    const block = value.slice(start, end).split("\n");
    const next = block
      .map((line, at) => (prefix === "1. " ? `${at + 1}. ` : prefix) + line)
      .join("\n");
    compose.text = value.slice(0, start) + next + value.slice(end);
    compose.edited();
    await tick();
    field.focus();
    field.setSelectionRange(start, start + next.length);
  }

  function showRendering(node: HTMLElement, html: string) {
    // Our own markup from parsed tokens: every piece of text in it is escaped.
    node.innerHTML = html;
    return {
      update(next: string) {
        node.innerHTML = next;
      },
    };
  }
</script>

<div class="md">
  <div class="tools" role="toolbar" aria-label={m.mail_rich_toolbar()}>
    <IconButton
      icon={TextBoldIcon}
      label={m.mail_rich_bold()}
      disabled={disabled || preview}
      onclick={() => void wrap("**")}
    />
    <IconButton
      icon={TextItalicIcon}
      label={m.mail_rich_italic()}
      disabled={disabled || preview}
      onclick={() => void wrap("*")}
    />
    <IconButton
      icon={TextUnderlineIcon}
      label={m.mail_rich_underline()}
      disabled={disabled || preview}
      onclick={() => void wrap("<u>", "</u>")}
    />
    <IconButton
      icon={TextStrikethroughIcon}
      label={m.mail_rich_strike()}
      disabled={disabled || preview}
      onclick={() => void wrap("~~")}
    />
    <IconButton
      icon={HighlighterIcon}
      label={m.mail_rich_highlight()}
      disabled={disabled || preview}
      onclick={() => void wrap("==")}
    />
    <span class="gap" aria-hidden="true"></span>
    <IconButton
      icon={Heading02Icon}
      label={m.mail_rich_heading({ level: 2 })}
      disabled={disabled || preview}
      onclick={() => void lines("## ")}
    />
    <IconButton
      icon={LeftToRightListBulletIcon}
      label={m.mail_rich_bullets()}
      disabled={disabled || preview}
      onclick={() => void lines("- ")}
    />
    <IconButton
      icon={LeftToRightListNumberIcon}
      label={m.mail_rich_numbers()}
      disabled={disabled || preview}
      onclick={() => void lines("1. ")}
    />
    <IconButton
      icon={QuoteDownIcon}
      label={m.mail_rich_quote()}
      disabled={disabled || preview}
      onclick={() => void lines("> ")}
    />
    <span class="gap" aria-hidden="true"></span>
    <IconButton
      icon={Link01Icon}
      label={m.mail_rich_link()}
      disabled={disabled || preview}
      onclick={() => void wrap("[", "](https://)", m.mail_rich_link_text())}
    />
    <IconButton
      icon={CodeIcon}
      label={m.mail_rich_code()}
      disabled={disabled || preview}
      onclick={() => void wrap("`")}
    />
    <IconButton
      icon={SourceCodeIcon}
      label={m.mail_rich_code_block()}
      disabled={disabled || preview}
      onclick={() => void wrap("\n```\n", "\n```\n")}
    />
    <IconButton
      icon={SquareRootSquareIcon}
      label={m.mail_rich_math()}
      disabled={disabled || preview}
      onclick={() => void wrap("$", "$", "x^2")}
    />
    <span class="push"></span>
    <IconButton
      icon={ViewIcon}
      label={m.mail_rich_preview()}
      active={preview}
      onclick={() => (preview = !preview)}
    />
  </div>
  {#if preview}
    <div
      class="preview"
      role="document"
      aria-label={m.mail_rich_preview()}
      use:showRendering={rendered}
    ></div>
  {:else}
    <div class="source" bind:this={box}>
      <TextArea
        label={m.mail_compose_body()}
        rows={14}
        bind:value={compose.text}
        oninput={() => compose.edited()}
        {disabled}
      />
    </div>
  {/if}
</div>

<style>
  .md {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-block-size: 0;
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
  }

  .gap {
    inline-size: 1px;
    block-size: 18px;
    margin-inline: 4px;
    background: var(--color-border);
  }

  .push {
    flex: 1;
  }

  .source {
    display: flex;
    flex: 1;
    flex-direction: column;
  }

  .source :global(.ui-field),
  .source :global(.ui-input-wrap) {
    flex: 1;
    display: flex;
    flex-direction: column;
  }

  .source :global(textarea) {
    flex: 1;
    min-block-size: 220px;
    font-family: var(--font-mono, monospace);
    line-height: 1.55;
    padding: 12px 14px;
    resize: none;
  }

  .preview {
    flex: 1;
    min-block-size: 220px;
    padding: 12px 14px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    overflow-y: auto;
    line-height: 1.55;
    overflow-wrap: anywhere;
  }

  .preview :global(blockquote) {
    margin: 0 0 0.6em;
    padding-inline-start: 10px;
    border-inline-start: 3px solid var(--color-border-strong);
    color: var(--color-muted);
  }

  .preview :global(code) {
    padding: 0 3px;
    border-radius: 3px;
    background: var(--color-fill);
    font-family: var(--font-mono, monospace);
  }

  .preview :global(pre) {
    padding: 8px 10px;
    border-radius: var(--radius-inset);
    background: var(--color-fill);
    overflow-x: auto;
  }

  .preview :global(mark) {
    background: var(--color-soft-lemon);
    color: inherit;
  }
</style>
