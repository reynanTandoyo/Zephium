<!--
  The rich-text body of a message (T-698), loaded only when the writer picks
  Rich text. Every change writes the HTML part (`compose.html`, with
  `$...$` math as MathML) and the plain-text part (`compose.text`, the same
  content as Markdown) into the compose session, which sends both.
-->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { Editor } from "@tiptap/core";
  import TextBoldIcon from "@hugeicons/core-free-icons/TextBoldIcon";
  import TextItalicIcon from "@hugeicons/core-free-icons/TextItalicIcon";
  import TextUnderlineIcon from "@hugeicons/core-free-icons/TextUnderlineIcon";
  import TextStrikethroughIcon from "@hugeicons/core-free-icons/TextStrikethroughIcon";
  import Heading01Icon from "@hugeicons/core-free-icons/Heading01Icon";
  import Heading02Icon from "@hugeicons/core-free-icons/Heading02Icon";
  import Heading03Icon from "@hugeicons/core-free-icons/Heading03Icon";
  import HighlighterIcon from "@hugeicons/core-free-icons/HighlighterIcon";
  import TextColorIcon from "@hugeicons/core-free-icons/TextColorIcon";
  import LeftToRightListBulletIcon from "@hugeicons/core-free-icons/LeftToRightListBulletIcon";
  import LeftToRightListNumberIcon from "@hugeicons/core-free-icons/LeftToRightListNumberIcon";
  import QuoteDownIcon from "@hugeicons/core-free-icons/QuoteDownIcon";
  import TextAlignLeftIcon from "@hugeicons/core-free-icons/TextAlignLeftIcon";
  import TextAlignCenterIcon from "@hugeicons/core-free-icons/TextAlignCenterIcon";
  import TextAlignRightIcon from "@hugeicons/core-free-icons/TextAlignRightIcon";
  import Link01Icon from "@hugeicons/core-free-icons/Link01Icon";
  import CodeIcon from "@hugeicons/core-free-icons/CodeIcon";
  import SourceCodeIcon from "@hugeicons/core-free-icons/SourceCodeIcon";
  import SquareRootSquareIcon from "@hugeicons/core-free-icons/SquareRootSquareIcon";
  import { signatureText, type ComposeSession } from "$domain/mail";
  import type { MailAccountV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import Menu from "$shared/ui/Menu";
  import type { MenuEntry } from "$shared/ui/Menu";
  import { docToMarkdown, outgoingHtml, safeHref, withMath } from "../lib/rich/markdown";
  import { signatureHtml } from "../lib/rich/signature";
  import {
    currentAlign,
    mailEditorExtensions,
    replaceSignature,
    setAlign,
    TEXT_COLORS,
    type Align,
  } from "../lib/rich/schema";

  let {
    compose,
    accounts,
    initial,
    disabled = false,
  }: {
    compose: ComposeSession;
    accounts: readonly MailAccountV1[];
    initial: string;
    disabled?: boolean;
  } = $props();

  let host = $state<HTMLDivElement | null>(null);
  let editor = $state.raw<Editor | null>(null);
  /** Bumped by every editor transaction, so pressed states follow the cursor. */
  let version = $state(0);
  let linking = $state(false);
  let linkValue = $state("");
  let linkProblem = $state(false);

  function publish(current: Editor, edited: boolean) {
    compose.html = outgoingHtml(withMath(current.getHTML()));
    compose.text = docToMarkdown(current.getJSON());
    if (edited) compose.edited();
  }

  onMount(() => {
    if (!host) return;
    const instance = new Editor({
      element: host,
      injectCSS: false,
      extensions: mailEditorExtensions(),
      content: initial,
      editorProps: {
        attributes: {
          class: "rich-doc",
          role: "textbox",
          "aria-multiline": "true",
          "aria-label": m.mail_compose_body(),
          spellcheck: "true",
        },
        // Links are written here, not followed.
        handleClick: (_view, _pos, event) =>
          Boolean((event.target as HTMLElement | null)?.closest("a")),
      },
      onUpdate: ({ editor: current }) => publish(current, true),
      onTransaction: () => (version += 1),
    });
    editor = instance;
    publish(instance, false);
    return () => {
      editor = null;
      instance.destroy();
    };
  });

  $effect(() => {
    editor?.setEditable(!disabled);
  });

  // The From picker changed: the signature block follows the account (T-699).
  let shownAccount = untrack(() => compose.account);
  $effect(() => {
    const id = compose.account;
    if (!editor || id === shownAccount) return;
    shownAccount = id;
    const account = accounts.find((a) => a.id === id);
    const text = account ? signatureText(account).trim() : "";
    replaceSignature(editor, account && text ? { html: signatureHtml(account), text } : null);
  });

  function on(name: string, attributes?: Record<string, unknown>): boolean {
    void version;
    return editor?.isActive(name, attributes) ?? false;
  }

  const align = $derived.by((): Align => {
    void version;
    return editor ? currentAlign(editor) : "left";
  });

  const run = (step: (chain: ReturnType<Editor["chain"]>) => ReturnType<Editor["chain"]>) => {
    if (editor) step(editor.chain().focus()).run();
  };

  const colorNames = $derived([
    m.mail_rich_color_red(),
    m.mail_rich_color_orange(),
    m.mail_rich_color_green(),
    m.mail_rich_color_blue(),
    m.mail_rich_color_purple(),
    m.mail_rich_color_grey(),
  ]);
  const colorEntries = $derived<MenuEntry[]>([
    ...TEXT_COLORS.map((color, at) => ({
      kind: "item" as const,
      id: color,
      label: colorNames[at] ?? color,
    })),
    { kind: "separator" },
    { kind: "item", id: "default", label: m.mail_rich_color_default() },
  ]);

  function pickColor(id: string) {
    if (id === "default") run((chain) => chain.unsetMark("textColor"));
    else run((chain) => chain.setMark("textColor", { color: id }));
  }

  function openLink() {
    linkValue = editor ? String(editor.getAttributes("link").href ?? "") : "";
    linkProblem = false;
    linking = !linking;
  }

  function applyLink() {
    if (!editor) return;
    const typed = linkValue.trim();
    const href = safeHref(/^[a-z][a-z0-9+.-]*:/iu.test(typed) ? typed : `https://${typed}`);
    if (!typed || !href) {
      linkProblem = true;
      return;
    }
    const { empty } = editor.state.selection;
    if (empty && !editor.isActive("link")) {
      run((chain) =>
        chain.insertContent({
          type: "text",
          text: href,
          marks: [{ type: "link", attrs: { href } }],
        }),
      );
    } else {
      run((chain) => chain.extendMarkRange("link").setMark("link", { href }));
    }
    linking = false;
  }

  function removeLink() {
    run((chain) => chain.extendMarkRange("link").unsetMark("link"));
    linking = false;
  }

  /** Wraps the selection in `$...$`; sent as a formula. */
  function insertMath() {
    if (!editor) return;
    const { from, to } = editor.state.selection;
    const selected = editor.state.doc.textBetween(from, to, " ");
    run((chain) => chain.insertContentAt({ from, to }, `$${selected || "x^2"}$`));
  }
</script>

<div class="rich" data-disabled={disabled || undefined}>
  <div class="tools" role="toolbar" aria-label={m.mail_rich_toolbar()}>
    <IconButton
      icon={TextBoldIcon}
      label={m.mail_rich_bold()}
      keys="Ctrl+B"
      active={on("bold")}
      {disabled}
      onclick={() => run((chain) => chain.toggleBold())}
    />
    <IconButton
      icon={TextItalicIcon}
      label={m.mail_rich_italic()}
      keys="Ctrl+I"
      active={on("italic")}
      {disabled}
      onclick={() => run((chain) => chain.toggleItalic())}
    />
    <IconButton
      icon={TextUnderlineIcon}
      label={m.mail_rich_underline()}
      keys="Ctrl+U"
      active={on("underline")}
      {disabled}
      onclick={() => run((chain) => chain.toggleMark("underline"))}
    />
    <IconButton
      icon={TextStrikethroughIcon}
      label={m.mail_rich_strike()}
      active={on("strike")}
      {disabled}
      onclick={() => run((chain) => chain.toggleStrike())}
    />
    <span class="gap" aria-hidden="true"></span>
    <IconButton
      icon={Heading01Icon}
      label={m.mail_rich_heading({ level: 1 })}
      active={on("heading", { level: 1 })}
      {disabled}
      onclick={() => run((chain) => chain.toggleHeading({ level: 1 }))}
    />
    <IconButton
      icon={Heading02Icon}
      label={m.mail_rich_heading({ level: 2 })}
      active={on("heading", { level: 2 })}
      {disabled}
      onclick={() => run((chain) => chain.toggleHeading({ level: 2 }))}
    />
    <IconButton
      icon={Heading03Icon}
      label={m.mail_rich_heading({ level: 3 })}
      active={on("heading", { level: 3 })}
      {disabled}
      onclick={() => run((chain) => chain.toggleHeading({ level: 3 }))}
    />
    <span class="gap" aria-hidden="true"></span>
    <IconButton
      icon={HighlighterIcon}
      label={m.mail_rich_highlight()}
      active={on("highlight")}
      {disabled}
      onclick={() => run((chain) => chain.toggleMark("highlight"))}
    />
    <span class="menu-slot">
      <Menu label={m.mail_rich_color()} entries={colorEntries} onselect={pickColor}>
        {#snippet trigger()}<Icon icon={TextColorIcon} size={16} />{/snippet}
      </Menu>
    </span>
    <span class="gap" aria-hidden="true"></span>
    <IconButton
      icon={LeftToRightListBulletIcon}
      label={m.mail_rich_bullets()}
      active={on("bulletList")}
      {disabled}
      onclick={() => run((chain) => chain.toggleBulletList())}
    />
    <IconButton
      icon={LeftToRightListNumberIcon}
      label={m.mail_rich_numbers()}
      active={on("orderedList")}
      {disabled}
      onclick={() => run((chain) => chain.toggleOrderedList())}
    />
    <IconButton
      icon={QuoteDownIcon}
      label={m.mail_rich_quote()}
      active={on("blockquote")}
      {disabled}
      onclick={() => run((chain) => chain.toggleBlockquote())}
    />
    <span class="gap" aria-hidden="true"></span>
    <IconButton
      icon={TextAlignLeftIcon}
      label={m.mail_rich_align_left()}
      active={align === "left"}
      {disabled}
      onclick={() => editor && setAlign(editor, "left")}
    />
    <IconButton
      icon={TextAlignCenterIcon}
      label={m.mail_rich_align_center()}
      active={align === "center"}
      {disabled}
      onclick={() => editor && setAlign(editor, "center")}
    />
    <IconButton
      icon={TextAlignRightIcon}
      label={m.mail_rich_align_right()}
      active={align === "right"}
      {disabled}
      onclick={() => editor && setAlign(editor, "right")}
    />
    <span class="gap" aria-hidden="true"></span>
    <IconButton
      icon={Link01Icon}
      label={m.mail_rich_link()}
      active={on("link") || linking}
      expanded={linking}
      haspopup="dialog"
      {disabled}
      onclick={openLink}
    />
    <IconButton
      icon={CodeIcon}
      label={m.mail_rich_code()}
      active={on("code")}
      {disabled}
      onclick={() => run((chain) => chain.toggleCode())}
    />
    <IconButton
      icon={SourceCodeIcon}
      label={m.mail_rich_code_block()}
      active={on("codeBlock")}
      {disabled}
      onclick={() => run((chain) => chain.toggleCodeBlock())}
    />
    <IconButton
      icon={SquareRootSquareIcon}
      label={m.mail_rich_math()}
      {disabled}
      onclick={insertMath}
    />
  </div>
  {#if linking}
    <div class="link-row">
      <Field
        label={m.mail_rich_link_address()}
        bind:value={linkValue}
        onkeydown={(event: KeyboardEvent) => {
          if (event.key === "Enter") {
            event.preventDefault();
            applyLink();
          }
        }}
      />
      <Button size="compact" onclick={applyLink}>{m.mail_rich_link_apply()}</Button>
      {#if on("link")}
        <Button size="compact" variant="ghost" onclick={removeLink}
          >{m.mail_rich_link_remove()}</Button
        >
      {/if}
      {#if linkProblem}<p class="bad" role="alert">{m.mail_rich_link_invalid()}</p>{/if}
    </div>
  {/if}
  <div class="host" bind:this={host}></div>
</div>

<style>
  .rich {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-field);
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    padding: 4px 6px;
    border-block-end: 1px solid var(--color-border);
  }

  .gap {
    inline-size: 1px;
    block-size: 18px;
    margin-inline: 4px;
    background: var(--color-border);
  }

  .menu-slot {
    display: inline-flex;
  }

  .link-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 6px;
    padding: 6px 8px;
    border-block-end: 1px solid var(--color-border);
  }

  .bad {
    flex-basis: 100%;
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  .host {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 220px;
    overflow-y: auto;
  }

  .host :global(.rich-doc) {
    flex: 1;
    padding: 12px 14px;
    line-height: 1.55;
    outline: none;
    overflow-wrap: anywhere;
  }

  .rich:focus-within {
    border-color: var(--color-field-ring);
  }

  .host :global(.rich-doc > :first-child) {
    margin-block-start: 0;
  }

  .host :global(.rich-doc p) {
    margin: 0 0 0.6em;
  }

  .host :global(.rich-doc blockquote) {
    margin: 0 0 0.6em;
    padding-inline-start: 10px;
    border-inline-start: 3px solid var(--color-border-strong);
    color: var(--color-muted);
  }

  .host :global(.rich-doc code) {
    padding: 0 3px;
    border-radius: 3px;
    background: var(--color-fill);
    font-family: var(--font-mono, monospace);
    font-size: 0.92em;
  }

  .host :global(.rich-doc pre) {
    padding: 8px 10px;
    border-radius: var(--radius-inset);
    background: var(--color-fill);
    overflow-x: auto;
  }

  .host :global(.rich-doc pre code) {
    padding: 0;
    background: none;
  }

  .host :global(.rich-doc mark) {
    background: var(--color-soft-lemon);
    color: inherit;
  }

  .host :global(.rich-doc a) {
    color: var(--color-accent);
    text-decoration: underline;
  }

  .host :global(.rich-doc [data-signature]) {
    color: var(--color-muted);
    user-select: none;
  }

  .host :global(.rich-doc ul),
  .host :global(.rich-doc ol) {
    margin: 0 0 0.6em;
    padding-inline-start: 1.4em;
  }

  .rich[data-disabled] {
    opacity: 0.7;
  }
</style>
