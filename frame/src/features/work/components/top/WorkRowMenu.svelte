<script lang="ts">
  import type { Snippet } from "svelte";
  import { ContextMenu, type MenuEntry } from "$shared/ui/Menu";
  import { Archive01Icon, ArrowReloadHorizontalIcon, PencilEdit02Icon } from "../../lib/icons";
  import * as m from "$shared/i18n/messages";

  let {
    archived,
    disabled = false,
    children,
    onrename,
    onarchive,
    onrestore,
  }: {
    archived: boolean;
    disabled?: boolean;
    /** The row; it gets the menu's opener for its own options button. */
    children: Snippet<[(x: number, y: number) => void]>;
    onrename: () => void;
    onarchive: () => void;
    onrestore: () => void;
  } = $props();

  let menu = $state<ReturnType<typeof ContextMenu> | undefined>();

  const entries = $derived<MenuEntry[]>([
    { kind: "item", id: "rename", label: m.work_rename(), icon: PencilEdit02Icon },
    archived
      ? { kind: "item", id: "restore", label: m.work_restore(), icon: ArrowReloadHorizontalIcon }
      : { kind: "item", id: "archive", label: m.work_archive(), icon: Archive01Icon },
  ]);

  function openAt(x: number, y: number) {
    if (disabled) return;
    menu?.open({ x, y });
  }

  function choose(id: string) {
    if (id === "rename") onrename();
    else if (id === "restore") onrestore();
    else if (id === "archive") onarchive();
  }
</script>

<div
  class="row-trigger"
  role="presentation"
  oncontextmenu={(event) => {
    event.preventDefault();
    openAt(event.clientX, event.clientY);
  }}
>
  {@render children(openAt)}
</div>
<ContextMenu
  bind:this={menu}
  label={m.work_rename()}
  {entries}
  returnFocus={() => false}
  onselect={choose}
/>

<style>
  .row-trigger {
    display: contents;
  }
</style>
