<script lang="ts" module>
  /** A click from the keyboard has no pointer: open at the control itself. */
  function middle(event: MouseEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  }
</script>

<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import PlugSocketIcon from "@hugeicons/core-free-icons/PlugSocketIcon";
  import type { McpServerSession } from "$domain/mcp-server";
  import { handleNativeSection } from "$features/settings";
  import { commands } from "$shared/ipc/bindings";
  import Icon from "$shared/ui/Icon";
  import type { MenuEntry } from "$shared/ui/Menu";
  import ContextMenu from "$shared/ui/Menu/LazyContextMenu.svelte";

  let { session }: { session: McpServerSession } = $props();

  const live = $derived(
    session.state?.enabled ? session.state.apps.filter((app) => app.live) : [],
  );
  const summary = $derived(m.settings_mcp_server_live({ count: live.length }));
  const names = $derived(live.map((app) => app.label).join(", "));

  // Set only by a Stop all that did not succeed; the sign stays up and says so.
  let failed = $state(false);
  const title = $derived(
    failed ? m.settings_mcp_server_error() : `${summary}: ${names}`,
  );

  let menu: ContextMenu | undefined;
  const entries = $derived<MenuEntry[]>([
    { kind: "heading", label: summary },
    ...live.map((app): MenuEntry => ({
      kind: "item",
      id: `app.${app.id}`,
      label: app.label,
      disabled: true,
    })),
    { kind: "separator" },
    { kind: "item", id: "settings", label: m.section_mcp_server() },
    { kind: "item", id: "stop", label: m.settings_mcp_server_stop_all(), danger: true },
  ]);

  async function select(id: string) {
    if (id === "settings") {
      handleNativeSection("settings.section.mcp-server");
      await commands.runCommand("browser.settings").catch(() => {});
    } else if (id === "stop") {
      failed = false;
      failed = !(await session.stopAll());
    }
  }
</script>

<!-- A slot with no height, always there: the sign is drawn in a layer above
     what stands over the dock, so nothing moves when it appears (DEC-022). -->
<div class="ai-sign-slot">
  {#if live.length > 0}
    <button
      type="button"
      class="ai-sign"
      data-failed={failed || undefined}
      {title}
      aria-label={title}
      aria-haspopup="menu"
      onclick={(event) =>
        menu?.open(
          event.detail === 0 ? { ...middle(event), opener: event.currentTarget } : event,
        )}
    >
      <Icon icon={PlugSocketIcon} size={14} />
      <span>{live.length}</span>
    </button>
  {/if}
</div>
<ContextMenu bind:this={menu} label={summary} {entries} onselect={select} />

<style>
  .ai-sign-slot {
    position: relative;
    z-index: 15;
    flex: none;
    height: 0;
  }

  .ai-sign {
    position: absolute;
    inset-block-end: -4px;
    inset-inline-end: var(--sidebar-inset);
    display: flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 7px;
    border: 1px solid var(--color-accent);
    border-radius: var(--radius-capsule);
    background: var(--color-float);
    color: var(--color-accent);
    font: inherit;
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    cursor: default;
  }

  .ai-sign:hover {
    background: var(--row-pressed);
  }

  .ai-sign:focus-visible {
    outline: 1.5px solid var(--color-text);
    outline-offset: 1px;
  }

  .ai-sign[data-failed] {
    border-color: var(--color-danger);
    color: var(--color-danger);
  }
</style>
