<script lang="ts">
  import { ArrowRight01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import "./group-hue.css";

  let {
    id,
    name,
    count,
    colour,
    expanded,
    renaming = false,
    motionKey,
    class: className = "",
    ontoggle,
    oncontextmenu,
    onrename,
    oncancel,
  }: {
    id: string;
    name: string;
    /** How many tabs the group holds. */
    count: number;
    /** The group's colour index, 0 to 9. */
    colour: number;
    expanded: boolean;
    /** The name is being edited in place. */
    renaming?: boolean;
    motionKey?: string;
    class?: string;
    ontoggle: () => void;
    oncontextmenu: (event: MouseEvent | KeyboardEvent) => void;
    /** The edited name; the list decides whether it is usable. */
    onrename: (name: string) => void;
    oncancel: () => void;
  } = $props();

  let input = $state<HTMLInputElement>();
  // A rename ends once: Enter or Escape, then the blur that follows must not
  // end it a second time.
  let settled = false;

  $effect(() => {
    if (!renaming) return;
    settled = false;
    input?.focus();
    input?.select();
  });

  function commit() {
    if (settled) return;
    settled = true;
    onrename(input?.value ?? name);
  }

  function cancel() {
    if (settled) return;
    settled = true;
    oncancel();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      cancel();
    }
  }

  function keyMenu(event: KeyboardEvent) {
    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
      event.preventDefault();
      oncontextmenu(event);
    }
  }
</script>

<li class={[className, `group-hue-${colour}`]} data-motion-key={motionKey} data-tab-group={id}>
  <div class="group-row">
    <button
      type="button"
      class="group-toggle"
      aria-expanded={expanded}
      tabindex={renaming ? -1 : undefined}
      onclick={ontoggle}
      oncontextmenu={(event) => {
        event.preventDefault();
        oncontextmenu(event);
      }}
      onkeydown={keyMenu}
    >
      <span class="group-dot" aria-hidden="true"></span>
      <span class="group-name" data-renaming={renaming || undefined}>{name}</span>
      <span class="group-count">{count}</span>
      <span class="group-chevron" data-expanded={expanded} aria-hidden="true"
        ><Icon icon={ArrowRight01Icon} size={12} /></span
      >
    </button>
    {#if renaming}
      <input
        bind:this={input}
        class="group-input"
        type="text"
        value={name}
        maxlength="64"
        aria-label={m.tab_group_name()}
        onkeydown={keydown}
        onblur={commit}
      />
    {/if}
  </div>
</li>

<style>
  /* One fixed-height row. Renaming lays an input over the name's own place,
     so the row, its dot and its count stay exactly where they were. */
  .group-row {
    position: relative;
    block-size: 34px;
  }

  .group-toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    inline-size: 100%;
    block-size: 100%;
    padding-inline: 8px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-label-secondary);
    font: inherit;
    font-size: 12px;
    text-align: start;
    cursor: default;
  }

  .group-toggle:hover {
    background: var(--color-fill);
    color: var(--color-text);
  }

  .group-dot {
    flex: none;
    inline-size: 10px;
    block-size: 10px;
    border-radius: 50%;
    background: var(--group-hue);
  }

  .group-name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    color: var(--color-text);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .group-name[data-renaming] {
    visibility: hidden;
  }

  .group-count {
    flex: none;
    color: var(--color-muted);
    font-variant-numeric: tabular-nums;
  }

  .group-chevron {
    display: flex;
    flex: none;
    transition: transform var(--motion-base) var(--ease-out);
  }

  .group-chevron[data-expanded="true"] {
    transform: rotate(90deg);
  }

  .group-input {
    position: absolute;
    inset-block: 4px;
    inset-inline: 26px 40px;
    min-inline-size: 0;
    padding: 0 6px;
    border: 1px solid var(--color-accent);
    border-radius: var(--radius-inset);
    background: var(--color-surface);
    color: var(--color-text);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
  }

  .group-input:focus-visible {
    outline: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .group-chevron {
      transition: none;
    }
  }
</style>
