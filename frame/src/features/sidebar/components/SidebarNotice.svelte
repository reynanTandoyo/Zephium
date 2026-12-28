<script lang="ts">
  import {
    Delete02Icon,
    Download01Icon,
    HourglassIcon,
    Link04Icon,
    ViewOffSlashIcon,
  } from "@hugeicons/core-free-icons";
  import * as attention from "$session/attention.svelte";
  import * as notices from "$session/notice.svelte";
  import Icon from "$shared/ui/Icon";

  /** Long enough to read two words, short enough to never be in the way. */
  const LINGER = 1800;
  /** A notice that offers an action stays long enough to be pressed. */
  const UNDO_LINGER = 6000;
  /** Matches the exit transition below. */
  const EXIT = 140;

  const GLYPHS = {
    link: Link04Icon,
    download: Download01Icon,
    focus: HourglassIcon,
    data: Delete02Icon,
    extension: ViewOffSlashIcon,
  };

  let current = $derived(notices.notice());
  let leaving = $state(false);

  $effect(() => {
    if (current?.kind === "focus" || current?.kind === "download") return attention.hold();
  });

  $effect(() => {
    const shown = current;
    if (!shown) return;
    const linger = shown.undo ? UNDO_LINGER : LINGER;
    leaving = false;
    const exit = setTimeout(() => (leaving = true), linger);
    const gone = setTimeout(() => notices.dismiss(shown.id), linger + EXIT);
    return () => {
      clearTimeout(exit);
      clearTimeout(gone);
    };
  });

  /** Reads the id first: run() may show a newer notice, which must survive. */
  function undo() {
    const shown = current;
    if (!shown?.undo) return;
    const { id } = shown;
    shown.undo.run();
    notices.dismiss(id);
  }
</script>

{#if current}
  {#key current.id}
    <div class="notice" class:leaving role="status">
      <span class="glyph" aria-hidden="true"><Icon icon={GLYPHS[current.kind]} size={15} /></span>
      <span class="text" class:wrap={!!current.undo}>{current.text}</span>
      {#if current.undo}
        <button type="button" class="undo" onclick={undo}>{current.undo.label}</button>
      {/if}
    </div>
  {/key}
{/if}

<style>
  .notice {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    margin: 6px var(--sidebar-inset);
    padding: 8px 12px 8px 8px;
    border-radius: var(--radius-row);
    background: var(--row-active);
    box-shadow: var(--row-rim);
    animation: rise var(--motion-base) var(--ease-emphasized) both;
  }

  .notice.leaving {
    opacity: 0;
    translate: 0 4px;
    transition:
      opacity var(--motion-fast) var(--ease-exit),
      translate var(--motion-fast) var(--ease-exit);
  }

  .glyph {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--radius-inset);
    background: var(--color-fill);
    color: var(--color-muted);
  }

  .text {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-label);
    font-weight: 500;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .text.wrap {
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .undo {
    flex: none;
    margin: 0;
    padding: 2px 6px;
    border: 0;
    border-radius: var(--radius-inset);
    background: none;
    color: var(--color-accent);
    font: inherit;
    font-size: var(--text-label);
    font-weight: 600;
    cursor: pointer;
  }

  .undo:hover {
    background: var(--color-fill);
  }

  .undo:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  @keyframes rise {
    from {
      opacity: 0;
      translate: 0 6px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .notice {
      animation: none;
    }

    .notice.leaving {
      transition: none;
    }
  }
</style>
