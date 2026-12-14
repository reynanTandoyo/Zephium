<script lang="ts">
  import { untrack } from "svelte";
  import { commands } from "$shared/ipc/bindings";
  import { ContextMenu, type MenuAction, type MenuEntry } from "$shared/ui/Menu";
  import { tabs } from "$domain/tabs";
  import { readingList } from "$domain/reading-list";
  import { pinTab } from "$session/web-panel.svelte";
  import { IS_WINDOWS } from "$shared/platform";
  import { tabMenuActions, tabMenuEntries } from "../lib/tab-menu";

  let menu: ContextMenu | undefined;
  let label = $state("");
  let actions = $state<MenuAction[]>([]);
  let entries = $state<MenuEntry[]>([]);
  let activeId = $state<string | null>(null);
  let activeCapture = $state<string | null>(null);
  let lastSeq = 0;

  $effect(() => {
    const req = tabs.tabMenuRequest();
    if (!req || req.seq === lastSeq) return;
    lastSeq = req.seq;
    untrack(() => {
      const ctx = tabs.tabMenuContext(req.id, req.media);
      const tab = tabs.tabs().find((candidate) => candidate.id === req.id);
      const isPrivate = tabs.profile()?.kind === "incognito";
      activeId = req.id;
      activeCapture = ctx.capture;
      label = tab?.title ?? "";
      actions = tabMenuActions(ctx);
      entries = tabMenuEntries(
        ctx,
        tabs.spaces(),
        tabs.activeSpace()?.id ?? null,
        isPrivate,
        IS_WINDOWS,
      );
      menu?.open({ x: req.x, y: req.y });
    });
  });

  function onselect(action: string) {
    if (activeId === null) return;
    if (action === "readingList") {
      const profile = tabs.profile()?.id;
      const tab = tabs.tabs().find((candidate) => candidate.id === activeId);
      if (profile && tab?.url) {
        void readingList.add(profile, tab.url, tab.title || tab.url);
      }
      return;
    }
    if (action === "pinPanel") {
      pinTab(activeId);
      return;
    }
    void commands.tabMenuRun(activeId, action, activeCapture).catch(() => {});
  }
</script>

<ContextMenu bind:this={menu} {label} {actions} {entries} {onselect} />
