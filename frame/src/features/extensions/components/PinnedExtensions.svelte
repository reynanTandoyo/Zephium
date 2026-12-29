<script lang="ts">
  import { extensions } from "$domain/extensions";
  import { pageSite } from "$domain/site-data";
  import { surface as browserPage } from "$domain/surface";
  import { tabs } from "$domain/tabs";
  import { webext } from "$domain/webext";
  import type { ExtensionActionView } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import { IS_MAC } from "$shared/platform";
  import type { MenuAction, MenuEntry } from "$shared/ui/Menu";
  import ContextMenu from "$shared/ui/Menu/LazyContextMenu.svelte";
  import ExtensionActionIcon from "./ExtensionActionIcon.svelte";
  import { holdWhilePopupOpen } from "$session/popup-hold";
  import { actOnButtonChoice, buttonMenu, openButtonMenu, type Choice } from "../lib/button-menu";

  // `compact` is the rail: the same buttons stacked in a column.
  let { compact = false }: { compact?: boolean } = $props();

  let profileId = $derived(tabs.profile()?.id ?? null);
  let tabId = $derived(tabs.activeId());
  let pinned = $derived.by(() => {
    const actions = new Map(
      extensions
        .activeActions(profileId, tabId)
        .map((action) => [action.runtime.install_id, action]),
    );
    return webext
      .list()
      .filter((extension) => extension.enabled && !extension.hidden)
      .map((extension) => ({
        installId: extension.install_id,
        extension,
        action: actions.get(extension.install_id) ?? null,
      }));
  });

  function invoke(event: MouseEvent, action: ExtensionActionView | null) {
    if (action === null) return;
    const target = event.currentTarget;
    if (profileId === null || tabId === null || !(target instanceof HTMLElement)) return;
    if (action.presents_popup) holdWhilePopupOpen();
    void extensions.invoke(profileId, tabId, action, target.getBoundingClientRect());
  }

  let menu = $state<ReturnType<typeof ContextMenu> | undefined>();
  let menuLabel = $state("");
  let menuActions = $state.raw<MenuAction[]>([]);
  let menuEntries = $state.raw<MenuEntry[]>([]);
  let menuInstall: string | null = null;

  function openMenu(event: MouseEvent, action: ExtensionActionView | null) {
    if (action === null) return;
    event.preventDefault();
    const target = event.currentTarget;
    if (profileId === null || !(target instanceof HTMLElement)) return;
    // The page's host lets a password manager be chosen for this site (T-617).
    const site = pageSite(tabs.activeTab()?.url)?.host ?? null;
    if (IS_MAC) {
      openButtonMenu(profileId, action, target.getBoundingClientRect(), site);
      return;
    }
    const built = buttonMenu(action, site);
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
</script>

<!--
  Sidebar extension buttons have one spot, in the dock over the kept sites (wide:
  a row, rail: a column). Each enabled extension gets one unless it is hidden
  from the sidebar (DEC-151); hiding keeps the extension switched on. The row is
  always shown while at least one button is shown. When the current page has no
  toolbar action (e.g. the New Tab), the button stays in place disabled with the
  extension's own icon and a tooltip so nothing appears or disappears per page.
  The tray on the address holds the rest.
-->
{#if pinned.length > 0}
  <div class="pins" data-compact={compact} role="group" aria-label={m.webext_page_title()}>
    {#each pinned as entry (entry.installId)}
      {@const action = entry.action}
      {@const name = action?.label || entry.extension.name || ""}
      {@const unavailable = action === null}
      {@const tooltip = unavailable
        ? name
          ? `${name} — ${m.webext_action_unavailable()}`
          : m.webext_action_unavailable()
        : name}
      <button
        type="button"
        class="pin"
        title={tooltip}
        aria-label={name || m.webext_action()}
        aria-haspopup={action?.presents_popup ? "dialog" : undefined}
        disabled={unavailable || !action.enabled || extensions.isInvoking(entry.installId)}
        data-pinned-extension={entry.installId}
        onclick={(event) => invoke(event, action)}
        oncontextmenu={(event) => openMenu(event, action)}
      >
        <span class="glyph">
          {#if action !== null}
            <ExtensionActionIcon rgba={action.icon_rgba_base64} />
            {#if action.badge.length > 0}
              <span aria-hidden="true" class="badge" data-unread={action.unread_badge}>
                {action.badge}
              </span>
            {/if}
          {:else if entry.extension.icon}
            <img src={entry.extension.icon} alt="" class="ext-icon" />
          {:else}
            <ExtensionActionIcon rgba={null} />
          {/if}
        </span>
      </button>
    {/each}
  </div>
{/if}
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
  /* A fixed row (the rail: a column) of buttons that never fades or moves. */
  .pins {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    min-inline-size: 0;
  }

  .pins[data-compact="true"] {
    flex-flow: column nowrap;
  }

  .pin {
    display: grid;
    place-items: center;
    inline-size: 30px;
    block-size: 30px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    cursor: default;
    outline: none;
    transition: background-color var(--motion-instant) var(--ease-smooth);
  }

  .pin:hover,
  .pin:focus-visible {
    background: var(--row-hover);
  }

  .pin:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .pin:active {
    background: var(--row-pressed);
  }

  .pin:disabled {
    opacity: 0.45;
  }

  .glyph {
    position: relative;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
  }

  .glyph :global(canvas),
  .ext-icon {
    width: 16px;
    height: 16px;
    object-fit: contain;
  }

  .badge {
    position: absolute;
    top: -5px;
    right: -8px;
    max-width: 26px;
    overflow: hidden;
    padding-inline: 3px;
    border-radius: var(--radius-capsule);
    background: var(--color-accent);
    font-size: 9px;
    font-weight: 600;
    line-height: 13px;
    color: var(--color-on-accent);
    white-space: nowrap;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  .badge[data-unread="true"] {
    background: var(--color-warning);
  }
</style>
