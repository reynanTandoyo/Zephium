<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import Menu, { type MenuEntry } from "$shared/ui/Menu";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import { AlertCircleIcon } from "../lib/icons";

  let { session }: { session: AssistSession } = $props();

  const tainted = $derived(session.context.tainted);
  const always = $derived(session.permission === "always_allow");
  const word = $derived(always ? m.ask2_permission_allow() : m.ask2_permission_ask());
  // The name says the mode and, when Mail was read, that changes ask: the notice
  // icon alone would not be announced.
  const name = $derived(
    [`${m.ask2_permission_label()}: ${word}`, tainted ? m.ask2_permission_tainted() : ""]
      .filter(Boolean)
      .join(". "),
  );
  const entries = $derived<MenuEntry[]>([
    {
      kind: "item",
      id: "always_ask",
      label: m.ask2_permission_ask(),
      checked: !always,
      radio: true,
    },
    {
      kind: "item",
      id: "always_allow",
      label: m.ask2_permission_allow(),
      checked: always,
      radio: true,
    },
  ]);

  /** Rust decides and the mode shown changes only after its yes: the frame only asks. */
  function choose(id: string) {
    const mode = id === "always_allow" ? "always_allow" : "always_ask";
    if (mode !== session.permission) void session.setPermission(mode);
  }

  let box = $state<HTMLElement>();
  // The native title the composer's own buttons use; the trigger is drawn by Menu.
  // Without the Mail notice it says the mode, which a narrow bar may cut short.
  $effect(() => {
    const text = tainted ? m.ask2_permission_tainted() : name;
    const button = box?.querySelector<HTMLElement>("button");
    if (button) button.title = text;
  });
</script>

<!-- A fixed slot in the composer bar: the two words are drawn in one cell, the
     unused one hidden, so switching the mode never changes the bar's width. -->
<span class="toggle" bind:this={box} inert={session.busy} data-busy={session.busy || undefined}>
  <Menu label={name} {entries} align="start" triggerClass="permission" onselect={choose}>
    {#snippet trigger()}
      <!-- The bar says the mode in a word; its name, tooltip and menu say it whole (T-783). -->
      <span class="words">
        <span class="word" class:unused={always}>{m.ask2_permission_ask_short()}</span>
        <span class="word" class:unused={!always}>{m.ask2_permission_allow_short()}</span>
      </span>
      <span
        class="flag"
        role={tainted ? "img" : undefined}
        aria-label={tainted ? m.ask2_permission_tainted() : undefined}
        aria-hidden={tainted ? undefined : "true"}
      >
        {#if tainted}<Icon icon={AlertCircleIcon} size={12} strokeWidth={2} />{/if}
      </span>
    {/snippet}
  </Menu>
</span>

<style>
  /* Its width does not change with the mode, but in a narrow bar with long
     words it gives way with an ellipsis rather than push the meter (T-758).
     It gives way first, before the model's name and never the effort (T-783),
     down to its mark and the start of its word. */
  .toggle {
    display: flex;
    flex: 0 1000 auto;
    min-inline-size: 44px;
  }

  .toggle[data-busy] {
    opacity: 0.45;
  }

  .toggle :global(.permission) {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-inline-size: 0;
    max-inline-size: 100%;
    block-size: 28px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-label);
    cursor: default;
  }

  .toggle :global(.permission:hover),
  .toggle :global(.permission[data-state="open"]) {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .toggle :global(.permission:focus-visible) {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }

  .words {
    display: grid;
    grid-template-columns: minmax(0, max-content);
    min-inline-size: 0;
  }

  .word {
    grid-area: 1 / 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .word.unused {
    visibility: hidden;
  }

  /* Always takes its place, so a notice never widens the trigger. */
  .flag {
    display: inline-grid;
    flex: none;
    place-items: center;
    inline-size: 12px;
    block-size: 12px;
    color: var(--color-warning);
  }
</style>
