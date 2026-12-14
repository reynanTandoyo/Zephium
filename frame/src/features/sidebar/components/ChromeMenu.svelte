<script lang="ts">
  import { untrack } from "svelte";
  import { commands } from "$shared/ipc/bindings";
  import { acceleratorKeys } from "$shared/lib/accelerator";
  import { IS_MAC, IS_WINDOWS } from "$shared/platform";
  import { ContextMenu, type MenuAction, type MenuEntry } from "$shared/ui/Menu";
  import { keymap } from "$domain/keymap";
  import { tabs } from "$domain/tabs";
  import { readingList } from "$domain/reading-list";
  import { pinTab } from "$session/web-panel.svelte";
  import { chromeMenu } from "../lib/chrome-menu";

  let menu: ContextMenu | undefined;
  let actions = $state<MenuAction[]>([]);
  let entries = $state<MenuEntry[]>([]);
  let lastSeq = 0;

  function keysFor(id: string): string | undefined {
    const accelerator = keymap.all().find((entry) => entry.id === id)?.accelerator;
    return accelerator ? acceleratorKeys(accelerator, IS_MAC).join(IS_MAC ? "" : "+") : undefined;
  }

  export function open(event: MouseEvent, page: boolean) {
    const built = chromeMenu({
      page,
      private: tabs.profile()?.kind === "incognito",
      sidePanels: IS_WINDOWS,
      canSplit: tabs.canSplitActive(),
      keys: keysFor,
    });
    actions = built.actions;
    entries = built.entries;
    menu?.open(event);
  }

  $effect(() => {
    const req = tabs.chromeMenuRequest();
    if (!req || req.seq === lastSeq) return;
    lastSeq = req.seq;
    untrack(() => {
      const built = chromeMenu({
        page: req.page,
        private: tabs.profile()?.kind === "incognito",
        sidePanels: IS_WINDOWS,
        canSplit: req.canSplit,
        keys: keysFor,
      });
      actions = built.actions;
      entries = built.entries;
      menu?.open({ x: req.x, y: req.y });
    });
  });

  function onselect(id: string) {
    if (id === "web_panel.pin") {
      const activeId = tabs.activeId();
      if (activeId) pinTab(activeId);
      return;
    }
    if (id === "reading_list.add") {
      const profile = tabs.profile()?.id;
      const activeId = tabs.activeId();
      const active = tabs.tabs().find((candidate) => candidate.id === activeId);
      if (profile && active?.url) {
        void readingList.add(profile, active.url, active.title || active.url);
      }
      return;
    }
    void commands.runCommand(id).catch(() => {});
  }
</script>

<ContextMenu bind:this={menu} label="Browser" {actions} {entries} {onselect} />
