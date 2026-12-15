<script lang="ts">
  import {
    Cancel01Icon,
    FolderMinusIcon,
    PaintBoardIcon,
    PencilEdit02Icon,
  } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import type { MenuEntry } from "$shared/ui/Menu";
  // The sidebar is a startup surface: the menu loads on first use (native asset budget).
  import ContextMenu from "$shared/ui/Menu/LazyContextMenu.svelte";
  import { tabGroups } from "$domain/tabs";
  import { groupMenuEntries, parseColourId } from "../lib/group-menu";

  let {
    onrename,
  }: {
    /** The group whose name the person chose to edit. */
    onrename: (group: string) => void;
  } = $props();

  let menu: ContextMenu | undefined;
  let group = $state<{ id: string; name: string } | null>(null);
  const entries = $derived<MenuEntry[]>(
    group === null
      ? []
      : groupMenuEntries(
          {
            rename: PencilEdit02Icon,
            colour: PaintBoardIcon,
            ungroup: FolderMinusIcon,
            close: Cancel01Icon,
          },
          tabGroups.groupColour(group.id),
        ),
  );

  export function open(event: MouseEvent | KeyboardEvent, next: { id: string; name: string }) {
    group = next;
    menu?.open(event);
  }

  function onselect(id: string) {
    if (group === null) return;
    const target = group.id;
    if (id === "rename") onrename(target);
    else if (id === "ungroup") void tabGroups.ungroup(target);
    else if (id === "close") void tabGroups.closeGroup(target);
    else {
      const colour = parseColourId(id);
      if (colour !== null) tabGroups.setGroupColour(target, colour);
    }
  }
</script>

<ContextMenu
  bind:this={menu}
  label={group?.name || m.tab_group_default_name()}
  {entries}
  {onselect}
/>
