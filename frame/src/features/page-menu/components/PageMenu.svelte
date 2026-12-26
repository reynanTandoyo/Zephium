<!--
  Fork (T-1249): shows the menu a page asked for and answers once: the chosen
  row, or that nothing was chosen. Escape gives the page the keyboard again; a
  click elsewhere leaves it where it went.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { commands, type PageMenuV1 } from "$shared/ipc/bindings";
  import { webext } from "$domain/webext";
  import * as m from "$shared/i18n/messages";
  import { ContextMenu, type MenuAction, type MenuEntry } from "$shared/ui/Menu";
  import { pageMenu, pageMenuChoice } from "../lib/page-menu";

  let { request }: { request: PageMenuV1 } = $props();

  let menu: ContextMenu | undefined;
  let actions = $state.raw<MenuAction[]>([]);
  let entries = $state.raw<MenuEntry[]>([]);
  /** The menu that still waits for its answer. */
  let open: number | null = null;
  let escaped = false;

  const send = (number: number, answer: Parameters<typeof commands.pageMenuAnswer>[1]) =>
    void commands.pageMenuAnswer(number, answer).catch(() => {});

  function settle(answer: Parameters<typeof commands.pageMenuAnswer>[1]) {
    if (open === null) return;
    const number = open;
    open = null;
    send(number, answer);
  }

  $effect(() => {
    const asked = request;
    untrack(() => {
      // A menu asked for while one is open ends that one natively.
      open = asked.menu;
      escaped = false;
      ({ actions, entries } = pageMenu(asked.rows, webext.list()));
      menu?.open({ x: asked.x ?? 0, y: asked.y ?? 0, opener: null });
      send(asked.menu, { type: "taken" });
    });
  });

  function onselect(id: string) {
    const choice = pageMenuChoice(id);
    if (choice === null) return;
    if ("row" in choice) {
      settle({ type: "row", row: choice.row });
      return;
    }
    settle({ type: "closed", back: true });
    void commands.runCommand(choice.command).catch(() => {});
  }

  function onopenchange(next: boolean) {
    // The choice is reported first, so this is a menu left without one.
    if (!next) queueMicrotask(() => settle({ type: "closed", back: escaped }));
  }

  $effect(() => () => settle({ type: "closed", back: false }));
</script>

<svelte:window
  onkeydowncapture={(event) => {
    if (event.key === "Escape") escaped = true;
  }}
  onblur={() => settle({ type: "closed", back: false })}
/>

<ContextMenu
  bind:this={menu}
  label={m.page_menu()}
  {actions}
  {entries}
  returnFocus={() => false}
  {onselect}
  {onopenchange}
/>
