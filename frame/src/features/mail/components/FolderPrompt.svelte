<!--
  A small card over the folder list that asks for a folder name (New folder,
  Rename), a time (Snooze, T-711) or for a yes (Delete folder, Empty Trash). It floats at a fixed
  position next to its anchor, so nothing in the list moves (DEC-022). Focus
  goes to the field, or to Cancel before a destructive yes; Tab stays inside,
  Escape cancels, and focus returns to whatever opened it.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import { layoutAnchor } from "$shared/ui/Menu/anchor";

  /** The longest folder level a person can type (the engine's bound). */
  const MAX_NAME = 255;
  const GAP = 4;
  const EDGE = 8;

  let {
    kind,
    title,
    value = "",
    confirmLabel,
    danger = false,
    anchor,
    error = "",
    fieldType = "text",
    fieldLabel,
    onsubmit,
    oncancel,
  }: {
    kind: "name" | "confirm";
    /** The heading for a name, or the whole question for a yes. */
    title: string;
    /** The name to start from (Rename). */
    value?: string;
    confirmLabel: string;
    danger?: boolean;
    /** Where the card opens: a box, or the element it belongs to. */
    anchor: DOMRect | HTMLElement;
    /** Why the server refused the last try; shown in its own slot. */
    error?: string;
    /** A name, or a local date and time (`datetime-local`). */
    fieldType?: "text" | "datetime-local";
    /** The field's label; a folder name by default. */
    fieldLabel?: string;
    onsubmit: (value: string) => void;
    oncancel: () => void;
  } = $props();

  const uid = $props.id();
  // svelte-ignore state_referenced_locally
  let name = $state(value.slice(0, MAX_NAME));
  let card = $state<HTMLElement | null>(null);
  let field = $state<HTMLInputElement | undefined>();
  let cancelButton = $state<HTMLButtonElement | undefined>();
  let confirmButton = $state<HTMLButtonElement | undefined>();
  let place = $state({ top: 0, left: 0 });
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;

  const trimmed = $derived(name.trim());
  const blocked = $derived(kind === "name" && trimmed.length === 0);

  function anchorBox(): DOMRect {
    return anchor instanceof HTMLElement
      ? (layoutAnchor(anchor)?.getBoundingClientRect() ?? anchor.getBoundingClientRect())
      : anchor;
  }

  /** Below the anchor, or above it when there is no room; always on screen. */
  function position() {
    if (!card) return;
    const box = anchorBox();
    const width = card.offsetWidth;
    const height = card.offsetHeight;
    const maxLeft = Math.max(EDGE, window.innerWidth - width - EDGE);
    const left = Math.min(Math.max(box.left, EDGE), maxLeft);
    const below = box.bottom + GAP;
    const top =
      below + height <= window.innerHeight - EDGE ? below : Math.max(EDGE, box.top - GAP - height);
    place = { top, left };
  }

  function restore() {
    if (opener?.isConnected) opener.focus();
  }

  function cancel() {
    restore();
    oncancel();
  }

  function submit(event?: Event) {
    event?.preventDefault();
    if (blocked) return;
    onsubmit(kind === "name" ? trimmed : "");
  }

  function focusables(): HTMLElement[] {
    return [field, cancelButton, confirmButton].filter(
      (el): el is HTMLInputElement | HTMLButtonElement => el !== undefined && !el.disabled,
    );
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      cancel();
      return;
    }
    if (event.key !== "Tab") return;
    const items = focusables();
    if (items.length === 0) return;
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = event.shiftKey
      ? at <= 0
        ? items.length - 1
        : at - 1
      : at === -1 || at === items.length - 1
        ? 0
        : at + 1;
    event.preventDefault();
    items[next]?.focus();
  }

  onMount(() => {
    position();
    void tick().then(() => {
      if (kind === "name") {
        field?.focus();
        if (fieldType === "text") field?.select();
      } else if (danger) {
        cancelButton?.focus();
      } else {
        confirmButton?.focus();
      }
    });
    const reposition = () => position();
    window.addEventListener("resize", reposition);
    return () => {
      window.removeEventListener("resize", reposition);
      // Closed from outside (a refresh, a mode switch): focus does not stay lost.
      if (card?.contains(document.activeElement)) restore();
    };
  });
</script>

<div
  bind:this={card}
  class="folder-prompt"
  role="dialog"
  aria-modal="false"
  aria-labelledby={`${uid}-title`}
  data-kind={kind}
  data-danger={danger || undefined}
  style:top={`${place.top}px`}
  style:left={`${place.left}px`}
  tabindex="-1"
  {onkeydown}
>
  <form onsubmit={submit}>
    {#if kind === "name"}
      <h3 class="title" id={`${uid}-title`}>{title}</h3>
      <label class="label" for={`${uid}-name`}>{fieldLabel ?? m.mail_folder_prompt_name()}</label>
      <input
        bind:this={field}
        bind:value={name}
        id={`${uid}-name`}
        class="name"
        type={fieldType}
        maxlength={fieldType === "text" ? MAX_NAME : undefined}
        autocomplete="off"
        spellcheck="false"
        aria-invalid={error ? "true" : undefined}
        aria-describedby={`${uid}-fault`}
      />
    {:else}
      <p class="question" id={`${uid}-title`}>{title}</p>
    {/if}
    <p class="fault" id={`${uid}-fault`} role="alert">{error}</p>
    <div class="actions">
      <Button size="compact" variant="ghost" bind:ref={cancelButton} onclick={cancel}>
        {m.mail_folder_prompt_cancel()}
      </Button>
      <Button
        size="compact"
        type="submit"
        variant={danger ? "danger" : "primary"}
        bind:ref={confirmButton}
        disabled={blocked}
      >
        {confirmLabel}
      </Button>
    </div>
  </form>
</div>

<style>
  .folder-prompt {
    position: fixed;
    z-index: 50;
    box-sizing: border-box;
    inline-size: min(300px, calc(100vw - 16px));
    padding: 12px;
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
    color: var(--color-text);
    font-size: var(--text-body);
    outline: none;
    animation: folder-prompt-in var(--motion-fast) var(--ease-out);
  }

  form {
    display: grid;
    gap: 8px;
    min-inline-size: 0;
  }

  .title {
    margin: 0;
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .label {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .name {
    box-sizing: border-box;
    inline-size: 100%;
    min-inline-size: 0;
    padding: 6px 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control-compact);
    background: var(--color-field);
    color: var(--color-text);
    font: inherit;
  }

  .name:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -1px;
  }

  .question {
    margin: 0;
    overflow-wrap: anywhere;
  }

  /* Always there and two lines high, so a refusal never resizes the card. */
  .fault {
    display: -webkit-box;
    min-block-size: 2lh;
    margin: 0;
    overflow: hidden;
    color: var(--color-danger);
    font-size: var(--text-label);
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  @keyframes folder-prompt-in {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .folder-prompt {
      animation: none;
    }
  }

  @media (forced-colors: active) {
    .folder-prompt {
      border: 1px solid CanvasText;
    }
  }
</style>
