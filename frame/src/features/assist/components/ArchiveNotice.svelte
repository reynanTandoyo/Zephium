<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import { Cancel01Icon } from "../lib/icons";

  // The Undo notice of an archived chat (T-792), the way Notes and Tasks offer
  // one: it stands over the end of the thread, waits while the pointer or the
  // keyboard is on it, and goes on its own after a while.
  let { session }: { session: AssistSession } = $props();

  /** Long enough to reach for, short enough not to linger over the next chat. */
  const VISIBLE_MS = 5000;

  const last = $derived(session.archived);
  let held = $state(false);
  // A notice that went while it was held (Undo, ×) cannot report leaving.
  $effect(() => {
    if (!last) held = false;
  });
  $effect(() => {
    const shown = last;
    if (!shown || held) return;
    const timer = setTimeout(() => session.dismissArchived(shown.serial), VISIBLE_MS);
    return () => clearTimeout(timer);
  });
</script>

{#if last}
  {#key last.serial}
    <div
      class="notice"
      role="status"
      data-archive-notice
      onpointerenter={() => (held = true)}
      onpointerleave={() => (held = false)}
      onfocusin={() => (held = true)}
      onfocusout={() => (held = false)}
    >
      <span class="notice-copy"
        >{m.assist_archived_notice({ title: last.title || m.assist_history_untitled() })}</span
      >
      <button type="button" class="notice-undo" onclick={() => void session.undoArchive()}
        >{m.assist_undo()}</button
      >
      <button
        type="button"
        class="notice-close"
        aria-label={m.assist_notice_dismiss()}
        onclick={() => session.dismissArchived(last.serial)}
        ><Icon icon={Cancel01Icon} size={13} /></button
      >
    </div>
  {/key}
{/if}

<style>
  .notice {
    position: absolute;
    inset-block-end: 10px;
    inset-inline-start: 50%;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 4px;
    box-sizing: border-box;
    max-inline-size: min(420px, calc(100% - 24px));
    padding: 4px 4px 4px 14px;
    border-radius: var(--radius-control);
    background: var(--color-float);
    box-shadow: var(--shadow-float);
    color: var(--color-text);
    font-size: var(--text-body);
    translate: -50% 0;
    animation: notice-in var(--motion-base) var(--ease-out);
  }

  .notice:dir(rtl) {
    translate: 50% 0;
  }

  @keyframes notice-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }

  .notice-copy {
    flex: 1;
    min-inline-size: 0;
    margin-inline-end: 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .notice-undo,
  .notice-close {
    display: inline-flex;
    flex: none;
    align-items: center;
    block-size: 28px;
    padding-inline: 10px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-weight: 550;
    cursor: default;
    outline: none;
    transition: background-color var(--motion-instant) var(--ease-smooth);
  }

  .notice-close {
    justify-content: center;
    inline-size: 28px;
    padding: 0;
    color: var(--color-muted);
  }

  .notice-undo:hover,
  .notice-close:hover {
    background: var(--color-fill-hover);
  }

  .notice-undo:focus-visible,
  .notice-close:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .notice {
      animation: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) .notice {
    animation: none;
  }
</style>
