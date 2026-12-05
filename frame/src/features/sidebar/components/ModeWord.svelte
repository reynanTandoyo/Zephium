<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import { tooltip } from "$shared/ui/Tooltip";
  import { surface } from "$domain/surface";
  import { untrack } from "svelte";
  import { chooseMode, modeOptions } from "../lib/modes";

  let {
    standalone = false,
    count = 0,
    badge = null,
  }: {
    standalone?: boolean;
    /** Unread mail in every inbox, named on the Mail mark. */
    count?: number;
    /** The capped count the Mail mark shows, or null for none. */
    badge?: string | null;
  } = $props();

  const modes = $derived(modeOptions());
  const current = $derived(surface.modeOf(surface.currentPage()));
  // Names the Mail mark with its count for assistive technology; the mark
  // itself shows only the capped count.
  const nameOf = (value: string, label: string) =>
    value === "mail" && badge !== null ? m.mode_mail_unread({ count }) : label;
  const index = $derived(
    Math.max(
      0,
      modes.findIndex((mode) => mode.value === current),
    ),
  );
  // The thumb stretches only on a change of side, never on arrival.
  let moved = $state(false);
  let seen: string | null = null;
  $effect(() => {
    const next = current;
    untrack(() => {
      if (seen !== null && seen !== next) moved = true;
      seen = next;
    });
  });

  // Arrows walk the column, one stop per mode; a step asks native for that mode,
  // so the thumb follows once it has moved there.
  function keydown(event: KeyboardEvent & { currentTarget: HTMLButtonElement }) {
    const step =
      event.key === "ArrowDown" || event.key === "ArrowRight"
        ? 1
        : event.key === "ArrowUp" || event.key === "ArrowLeft"
          ? -1
          : 0;
    if (step === 0 || modes.length < 2) return;
    event.preventDefault();
    const next = modes[(index + step + modes.length) % modes.length];
    if (!next) return;
    chooseMode(next.value);
    const cells = event.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>(".mode");
    cells?.[modes.indexOf(next)]?.focus();
  }
</script>

<!--
  The rail's modes as one small switch: a mark for each, a thumb under the one
  you are in that slides down the column once native has moved there, and a click on
  another goes. Names come on hover and to assistive technology.
-->
<div
  class="mode-switch"
  style:--count={modes.length}
  style:--index={index}
  data-mode={current}
  data-moved={moved}
  data-standalone={standalone}
  role="group"
  aria-label={m.ui_mode_work_hint()}
>
  <span class="thumb" aria-hidden="true"></span>
  {#each modes as mode (mode.value)}<button
      type="button"
      class="mode"
      aria-pressed={current === mode.value}
      aria-label={nameOf(mode.value, mode.label)}
      use:tooltip={{ label: mode.label }}
      onkeydown={keydown}
      onclick={() => {
        if (current !== mode.value) chooseMode(mode.value);
      }}
      ><Icon
        icon={mode.icon}
        size={16}
        strokeWidth={1.7}
      />{#if mode.value === "mail" && badge !== null}<span class="count" aria-hidden="true"
          >{badge}</span
        >{/if}</button
    >{/each}
</div>

<style>
  .mode-switch {
    /* Each mode is as big as a tab's tile in the rail, and its mark as big as a
       tab's (16px), so the four read as part of the same column (DEC-022). */
    --cell: var(--row-sidebar);

    position: relative;
    display: grid;
    grid-template-columns: var(--cell);
    grid-template-rows: repeat(var(--count), var(--cell));
    inline-size: max-content;
    gap: 0;
    padding: 2px;
    border-radius: var(--radius-capsule);
    background: var(--color-fill);
    box-shadow: var(--row-rim);
  }

  /* The expanded switch's own thumb, lifted on the glass rather than laid on
     it as a disc, and it travels like liquid: drawn out along the way, round
     again on arrival. */
  .thumb {
    position: absolute;
    inset-block-start: 2px;
    inset-inline: 2px;
    block-size: var(--cell);
    border-radius: var(--radius-capsule);
    background: var(--row-active);
    box-shadow: var(--shine-top);
    translate: 0 calc(var(--cell) * var(--index));
    transition: translate var(--motion-base) var(--ease-spring);
  }

  .mode-switch[data-moved="true"] .thumb {
    animation: thumb-travel var(--motion-base) var(--ease-out);
  }

  @keyframes thumb-travel {
    40% {
      scale: 0.94 1.22;
    }
  }

  .mode {
    position: relative;
    display: grid;
    place-items: center;
    inline-size: var(--cell);
    block-size: var(--cell);
    padding: 0;
    border: 0;
    border-radius: var(--radius-capsule);
    background: transparent;
    color: var(--color-muted);
    cursor: default;
    transition:
      color var(--motion-fast) var(--ease-out),
      scale var(--motion-base) var(--ease-spring);
  }

  .mode:hover {
    color: var(--color-text);
  }

  .mode:active {
    scale: 0.9;
    transition-duration: var(--motion-instant);
  }

  .mode[aria-pressed="true"] {
    color: var(--color-text);
  }

  .mode:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  /* Unread mail: a small count pinned to the Mail mark's corner. */
  .count {
    position: absolute;
    inset-block-start: -3px;
    inset-inline-end: -4px;
    min-inline-size: 13px;
    height: 13px;
    box-sizing: border-box;
    padding-inline: 3px;
    border-radius: var(--radius-capsule);
    background: var(--color-accent);
    color: var(--color-on-accent);
    font-size: 8px;
    font-weight: 600;
    line-height: 13px;
    text-align: center;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }

  @media (prefers-reduced-motion: no-preference) {
    .count {
      animation: count-in var(--motion-fast) var(--ease-spring);
    }
  }

  @keyframes count-in {
    from {
      scale: 0.5;
      opacity: 0;
    }
  }

  /* Beside a tool panel the rail has no header to hold it off the window's
     edge or to end it, so it carries that space itself. */
  .mode-switch[data-standalone="true"] {
    align-self: center;
    margin-block: 8px 14px;
  }

  @media (prefers-reduced-motion: reduce) {
    .thumb {
      transition: none;
    }

    .mode-switch[data-moved="true"] .thumb {
      animation: none;
    }
  }
</style>
