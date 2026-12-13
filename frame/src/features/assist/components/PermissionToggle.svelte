<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import Menu, { type MenuEntry } from "$shared/ui/Menu";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import LockIcon from "@hugeicons/core-free-icons/LockIcon";
  import LockOpenIcon from "@hugeicons/core-free-icons/LockOpenIcon";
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
  // The bar shows only the lock, so the tooltip says the mode and, after Mail
  // was read, the notice as well.
  $effect(() => {
    const button = box?.querySelector<HTMLElement>("button");
    if (button) button.title = name;
  });
</script>

<!-- A fixed square in the composer bar, like + beside it: the mode is a closed
     or an open lock, and its name, tooltip and menu say it in words. No word in
     any language takes room from the model and its level (T-783), and switching
     the mode or a Mail notice never changes the bar's width. -->
<span
  class="toggle"
  bind:this={box}
  inert={session.busy}
  data-busy={session.busy || undefined}
  data-mode={session.permission}
>
  <Menu label={name} {entries} align="start" triggerClass="permission" onselect={choose}>
    {#snippet trigger()}
      <span class="mark" aria-hidden="true">
        <Icon icon={always ? LockOpenIcon : LockIcon} size={15} strokeWidth={1.8} />
      </span>
      {#if tainted}<span class="flag" role="img" aria-label={m.ask2_permission_tainted()}
          ><Icon icon={AlertCircleIcon} size={10} strokeWidth={2.4} /></span
        >{/if}
    {/snippet}
  </Menu>
</span>

<style>
  .toggle {
    display: flex;
    flex: none;
  }

  .toggle[data-busy] {
    opacity: 0.45;
  }

  .toggle :global(.permission) {
    position: relative;
    display: grid;
    place-items: center;
    inline-size: 28px;
    block-size: 28px;
    padding: 0;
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

  .mark {
    display: grid;
    place-items: center;
  }

  /* Pinned to the lock's corner, out of the flow: a notice never moves anything. */
  .flag {
    position: absolute;
    inset-block-start: 2px;
    inset-inline-end: 1px;
    display: grid;
    place-items: center;
    inline-size: 12px;
    block-size: 12px;
    border-radius: 50%;
    background: var(--row-active);
    color: var(--color-warning);
  }
</style>
