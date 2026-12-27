<script lang="ts">
  import { untrack } from "svelte";
  import { commands } from "$shared/ipc/bindings";
  import { ContextMenu, type MenuAction, type MenuEntry } from "$shared/ui/Menu";
  import * as m from "$shared/i18n/messages";
  import { tabs, tabGroups, essentials } from "$domain/tabs";
  import { preferences } from "$domain/preferences";
  import { readingList } from "$domain/reading-list";
  import { mcpAgentTabs } from "$domain/mcp-server";
  import {
    tabMenuActions,
    tabMenuEntries,
    AGENT_STOP,
    ESSENTIAL_EDIT,
    GROUP_NEW,
    parseGroupId,
  } from "../lib/tab-menu";
  import { canPutToSleep, shownTabIds } from "../lib/tab-sleep";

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
      const node = tabs
        .sidebarNodes()
        .find((candidate) => candidate.kind.type === "tab" && candidate.kind.tab_id === req.id);
      const groups = tabs
        .sidebarNodes()
        .flatMap((candidate) =>
          tabGroups.isGroupNode(candidate) && candidate.kind.type === "folder"
            ? [{ id: candidate.id, name: candidate.kind.name }]
            : [],
        );
      // Fork (T-1042): the tab in front, a shown split pane, sound, capture and kept-awake
      // sites are never offered; the shell checks again.
      const sleep =
        preferences.value("performance.sleep") === "false"
          ? null
          : canPutToSleep(tab, {
              activeId: tabs.activeId(),
              shownIds: shownTabIds(tabs.activeId(), tabs.splitGroup()),
              keepAlive: ctx.keep_alive,
            });
      entries = tabMenuEntries(
        ctx,
        tabs.spaces(),
        tabs.activeSpace()?.id ?? null,
        isPrivate,
        {
          // An open tab: not an Essential or a pinned one, not the media menu.
          groupable: !req.media && node?.section === "today",
          groups,
          current:
            node?.parent_id !== null && node?.parent_id !== undefined ? node.parent_id : null,
        },
        req.media ? null : sleep,
        mcpAgentTabs.appFor(req.id) !== null,
      );
      menu?.open({ x: req.x, y: req.y });
    });
  });

  function onselect(action: string) {
    if (activeId === null) return;
    if (action === AGENT_STOP) {
      void mcpAgentTabs.stop(activeId);
      return;
    }
    if (action === "readingList") {
      const profile = tabs.profile()?.id;
      const tab = tabs.tabs().find((candidate) => candidate.id === activeId);
      if (profile && tab?.url) {
        void readingList.add(profile, tab.url, tab.title || tab.url);
      }
      return;
    }
    // Fork (T-1305): Edit opens the Edit window; native is not asked.
    if (action === ESSENTIAL_EDIT) {
      essentials.openEdit(activeId);
      return;
    }
    // Fork (T-949): group choices go to the groups command, not the tab menu's.
    if (action === GROUP_NEW) {
      void tabGroups.createGroup([activeId], m.tab_group_default_name());
      return;
    }
    const group = parseGroupId(action);
    if (group !== undefined) {
      void tabGroups.moveTabToGroup(activeId, group);
      return;
    }
    void commands.tabMenuRun(activeId, action, activeCapture).catch(() => {});
  }
</script>

<ContextMenu bind:this={menu} {label} {actions} {entries} {onselect} />
