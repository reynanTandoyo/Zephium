<script lang="ts">
  import { tick } from "svelte";
  import ViewIcon from "@hugeicons/core-free-icons/ViewIcon";
  import { extensions } from "$domain/extensions";
  import { surface as browserPage } from "$domain/surface";
  import { tabs } from "$domain/tabs";
  import { webext } from "$domain/webext";
  import * as m from "$shared/i18n/messages";
  import { IS_MAC } from "$shared/platform";
  import Icon from "$shared/ui/Icon";
  import type { MenuAction, MenuEntry } from "$shared/ui/Menu";
  import ContextMenu from "$shared/ui/Menu/LazyContextMenu.svelte";
  import ExtensionActionIcon from "./ExtensionActionIcon.svelte";
  import { holdWhilePopupOpen } from "$session/popup-hold";
  import { actOnButtonChoice, buttonMenu, openButtonMenu, type Choice } from "../lib/button-menu";

  let profileId = $derived(tabs.profile()?.id ?? null);
  let tabId = $derived(tabs.activeId());
  let actions = $derived(extensions.activeActions(profileId, tabId));
  let shortcut = $derived(extensions.actionShortcut(profileId, tabId));
  let actionRoot = $state<HTMLDivElement>();
  // Fork (T-978, T-1531): a visible extension already has its button in the
  // sidebar, so the menu lists only the hidden ones, each with a button to show
  // it there again. One the install catalog does not know yet has no sidebar
  // button either, so it is listed until the catalog arrives. No whitespace is
  // left inside the group, so `.actions:empty` still hides it when no rows remain.
  const isHidden = (installId: string) => webext.byInstall(installId)?.hidden ?? true;
  let rows = $derived(actions.filter((action) => isHidden(action.runtime.install_id)));

  // The menu holding the rows closes when one is chosen, so a popup hangs
  // from the extension's sidebar button when it has one, else from the
  // menu's own button, which stays, rather than from a vanished row.
  const anchor = (row: HTMLElement) =>
    (
      document.querySelector<HTMLElement>(
        `[data-pinned-extension="${row.dataset.extensionInstall}"]`,
      ) ??
      row.closest(".ui-disclosure")?.querySelector<HTMLElement>(":scope > button") ??
      row
    ).getBoundingClientRect();

  function invoke(event: MouseEvent, action: (typeof actions)[number]) {
    const target = event.currentTarget;
    if (profileId === null || tabId === null || !(target instanceof HTMLButtonElement)) return;
    if (action.presents_popup) holdWhilePopupOpen();
    void extensions.invoke(profileId, tabId, action, anchor(target));
  }

  // Fork (T-1556): showing a hidden extension removes its row, and the button
  // that had the focus goes with it, so the focus drops to the body and Escape
  // has nothing to close the panel with. Once the row is gone, the focus moves to
  // the same button of the next row, else of the row before, else to the nearest
  // focusable parent (the tray body, where the panel's Escape listens). Nothing
  // moves when the focus was elsewhere.
  async function showInSidebar(event: MouseEvent, id: string) {
    const pin = event.currentTarget;
    const row = pin instanceof HTMLElement ? pin.closest<HTMLElement>(".row") : null;
    const focusWasHere = row !== null && row.contains(document.activeElement);
    const rowsNow = [...(actionRoot?.querySelectorAll<HTMLElement>(":scope > .row") ?? [])];
    const at = row === null ? -1 : rowsNow.indexOf(row);
    const pinOf = (candidate: HTMLElement | undefined) =>
      candidate?.querySelector<HTMLElement>(".pin") ?? null;
    const sameButton = at < 0 ? null : (pinOf(rowsNow[at + 1]) ?? pinOf(rowsNow[at - 1]));
    void webext.setHidden(id, false);
    if (row === null || !focusWasHere) return;
    await tick();
    if (row.isConnected) return;
    (sameButton ?? actionRoot?.closest<HTMLElement>("[tabindex]"))?.focus();
  }

  let menu = $state<ReturnType<typeof ContextMenu> | undefined>();
  let menuLabel = $state("");
  let menuActions = $state.raw<MenuAction[]>([]);
  let menuEntries = $state.raw<MenuEntry[]>([]);
  let menuInstall: string | null = null;

  function openMenu(event: MouseEvent, action: (typeof actions)[number]) {
    event.preventDefault();
    event.stopPropagation();
    const target = event.currentTarget;
    if (profileId === null || !(target instanceof HTMLElement)) return;
    if (IS_MAC) {
      openButtonMenu(profileId, action, target.getBoundingClientRect());
      return;
    }
    const built = buttonMenu(action);
    if (!built) return;
    menuInstall = action.runtime.install_id;
    menuLabel = built.label;
    menuActions = built.actions;
    menuEntries = built.entries;
    menu?.open(event);
  }

  function handleMenuSelect(choice: string) {
    if (!menuInstall) return;
    actOnButtonChoice(choice as Choice, menuInstall, () => {
      void browserPage.open("extensions");
    });
  }

  $effect(() => {
    const request = shortcut;
    const root = actionRoot;
    if (request === null || root === undefined || profileId === null || tabId === null) return;
    const action = actions.find(
      (candidate) =>
        candidate.runtime.install_id === request.runtime.install_id &&
        candidate.runtime.generation === request.runtime.generation &&
        candidate.revision === request.action_revision,
    );
    if (action === undefined || !action.enabled) return;
    const installId = request.runtime.install_id;
    // Fork (T-978, T-1531): a visible extension has no row here; its sidebar
    // button anchors the popup (the group itself when that button is not drawn),
    // and the action's own state stands for the row's disabled check. A hidden
    // one has its row here, and the popup hangs from that row (see anchor).
    const inSidebar = !isHidden(installId);
    const button = inSidebar
      ? (document.querySelector<HTMLElement>(`[data-pinned-extension="${installId}"]`) ?? root)
      : [...root.querySelectorAll<HTMLButtonElement>("button[data-extension-install]")].find(
          (candidate) => candidate.dataset.extensionInstall === installId,
        );
    if (button === undefined) return;
    const busy = inSidebar
      ? extensions.isInvoking(installId)
      : (button as HTMLButtonElement).disabled;
    if (busy) return;
    if (!extensions.consumeActionShortcut(request.projection_revision)) return;
    void extensions.invoke(profileId, tabId, action, anchor(button));
  });
</script>

<!--
  The hidden extensions' own buttons, as rows of the tray: the icon and its
  badge, the name, and a button that shows the extension in the sidebar again.
  Choosing one closes the panel around them. At rail width they are rows of
  the column's native menu instead.
-->
<div
  bind:this={actionRoot}
  class="actions"
  role="group"
  aria-label={m.webext_page_title()}
  data-zephium-extension-actions
>
  {#each rows as action (action.runtime.install_id)}
    {@const installed = webext.byInstall(action.runtime.install_id)}
    {@const name = action.label || installed?.name || m.webext_action()}
    <div class="row">
      <button
        type="button"
        data-dismiss
        aria-haspopup={action.presents_popup ? "dialog" : undefined}
        title={name}
        disabled={!action.enabled || extensions.isInvoking(action.runtime.install_id)}
        data-extension-install={action.runtime.install_id}
        class="item"
        onclick={(event) => invoke(event, action)}
        oncontextmenu={(event) => openMenu(event, action)}
      >
        <span class="glyph">
          <ExtensionActionIcon rgba={action.icon_rgba_base64} />
          {#if action.badge.length > 0}
            <span aria-hidden="true" class="badge" data-unread={action.unread_badge}>
              {action.badge}
            </span>
          {/if}
        </span>
        <span class="name">{name}</span>
      </button>
      {#if installed}
        <button
          type="button"
          class="pin"
          aria-label={m.webext_show()}
          title={m.webext_show()}
          onclick={(event) => void showInSidebar(event, installed.id)}
        >
          <Icon icon={ViewIcon} size={14} />
        </button>
      {/if}
    </div>
  {/each}
</div>
{#if !IS_MAC}
  <ContextMenu
    bind:this={menu}
    label={menuLabel}
    actions={menuActions}
    entries={menuEntries}
    onselect={handleMenuSelect}
  />
{/if}

<style>
  .actions {
    display: flex;
    flex-direction: column;
    padding-block-end: 2px;
  }

  .actions:empty {
    display: none;
  }

  .row {
    display: flex;
    align-items: center;
    padding-inline-end: calc(var(--menu-item-inset) - 4px);
  }

  .item {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-inline-size: 0;
    block-size: var(--menu-row);
    padding-inline: calc(var(--menu-item-inset) - 1px) 6px;
    border: 0;
    border-radius: var(--radius-inset);
    background: none;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-body);
    text-align: start;
    cursor: default;
    outline: none;
    transition: background-color var(--motion-instant) var(--ease-smooth);
  }

  .item:hover,
  .item:focus-visible {
    background: var(--row-hover);
  }

  .item:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .item:active {
    background: var(--row-pressed);
  }

  .item:disabled {
    opacity: 0.45;
  }

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  /* Shown with the pointer on its row. */
  .pin {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 26px;
    block-size: 26px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-inset);
    background: none;
    color: var(--color-faint);
    cursor: default;
    opacity: 0;
    outline: none;
    transition:
      opacity var(--motion-instant) var(--ease-smooth),
      background-color var(--motion-instant) var(--ease-smooth);
  }

  .pin:focus-visible {
    opacity: 1;
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .pin:hover {
    background: var(--row-hover);
    color: var(--color-text);
  }

  .row:hover .pin {
    opacity: 1;
  }

  .glyph {
    position: relative;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
  }

  .glyph :global(canvas) {
    width: 18px;
    height: 18px;
  }

  .badge {
    position: absolute;
    top: -5px;
    right: -8px;
    max-width: 30px;
    overflow: hidden;
    padding-inline: 4px;
    border-radius: var(--radius-capsule);
    background: var(--color-accent);
    box-shadow: 0 0 0 1.5px var(--color-menu);
    font-size: 9px;
    font-weight: 600;
    line-height: 14px;
    color: var(--color-on-accent);
    white-space: nowrap;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  .badge[data-unread="true"] {
    background: var(--color-warning);
  }
</style>
