<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { onMount } from "svelte";
  import { IncognitoIcon, Settings02Icon, UserIcon } from "@hugeicons/core-free-icons";
  import { commands } from "$shared/ipc/bindings";
  import * as tools from "$session/tools.svelte";
  import type { ToolKind } from "$session/tools.svelte";
  import { askStatus } from "$domain/ai";
  import { preferences } from "$domain/preferences";
  import { surface as browserPage } from "$domain/surface";
  import { tabs } from "$domain/tabs";
  import { drawn, profiles } from "$domain/profiles";
  import Disclosure from "$shared/ui/Disclosure";
  import Icon from "$shared/ui/Icon";
  import type { MenuAction, MenuEntry } from "$shared/ui/Menu";
  import ContextMenu from "$shared/ui/Menu/LazyContextMenu.svelte";
  import ProfileAvatar from "$shared/ui/ProfileAvatar";
  import {
    ASK_TOOL,
    RECORD_TOOLS,
    RESOURCES_TOOL,
    SHELF_TOOLS,
    toolPresentation,
  } from "../lib/dock-tools";
  import NoticePip from "./NoticePip.svelte";
  import { readingList } from "$domain/reading-list";
  import { keymap } from "$domain/keymap";
  import { acceleratorKeys } from "$shared/lib/accelerator";
  import { IS_MAC } from "$shared/platform";

  let { compact = false, roomy = false }: { compact?: boolean; roomy?: boolean } = $props();
  // Down a rail alone the stack is glyphs; with a tool or Work beside the
  // rail it has room to name them, as in the full column.
  const glyphs = $derived(compact && !roomy);
  onMount(() => {
    void profiles.retain();
    return () => profiles.release();
  });
  const name = $derived(tabs.profile()?.name ?? profiles.current()?.name ?? "");
  const others = $derived(profiles.inPrivate() ? [] : profiles.others());
  const privately = $derived(profiles.inPrivate() || tabs.profile()?.kind === "incognito");
  /** The private window is open behind the regular tabs, and this brings it back. */
  const aside = $derived(profiles.privateAside());
  const privateLabel = $derived(aside ? m.private_return() : m.browse_incognito_window());
  /** The profile's own picture, drawn exactly as Settings > Profiles draws it.
   *  An avatar never edited is its initials in its colour (T-824). A private
   *  window shows none. */
  const face = $derived.by((): ReturnType<typeof drawn> | null => {
    if (privately) return null;
    const current = profiles.current();
    return current ? drawn(current) : null;
  });
  // A tool whose feature is off is not offered here either.
  const shelf = $derived<ToolKind[]>([
    ...(preferences.aiEnabled() && !privately ? [ASK_TOOL] : []),
    ...SHELF_TOOLS.filter((kind) => preferences.enabled(kind)),
    RESOURCES_TOOL,
  ]);
  const groups = $derived([shelf, RECORD_TOOLS].filter((group) => group.length > 0));
  // Rows settle in nearest the case first, so each counts from the bottom:
  // Settings, the tools, then who you are.
  const toolRows = $derived(groups.reduce((sum, group) => sum + group.length, 0));
  const headStep = $derived(toolRows + 1);
  // Whether the AI works, waits or is done while Ask Zephium is not on screen.
  const ask = $derived.by(() => {
    const open = tools.activeTool() === ASK_TOOL || browserPage.currentPage() === "ask";
    return open || !shelf.includes(ASK_TOOL) ? null : askStatus.state();
  });
  const ASK_WORDS = {
    running: m.ask2_tab_running,
    waiting: m.ask2_tab_waiting,
    done: m.ask2_tab_done,
  };
  const askWords = $derived(ask ? ASK_WORDS[ask]() : null);
  const spoken = (label: string, words: string | null) => (words ? `${label} — ${words}` : label);
  function pick(kind: ToolKind) {
    if (tools.activeTool() === kind) tools.close();
    else tools.open(kind);
  }
  // Each row says its key, so the menu teaches the way past itself.
  function keysFor(command: string) {
    const accelerator = keymap.all().find((entry) => entry.id === command)?.accelerator;
    return accelerator ? acceleratorKeys(accelerator, IS_MAC).join(IS_MAC ? "" : "+") : null;
  }
  const named = (label: string, keys: string | null) => (keys ? `${label}  ${keys}` : label);

  /**
   * How far a key stands clear of its name on their shared line. Small enough
   * that every English row fits the default 220px column; the stack may not
   * grow past the column, because the page is a native view laid over the
   * chrome (stage.rs raises the chrome only for a hidden sidebar's card), so
   * anything wider would vanish beneath it. Where a name still does not fit
   * (a narrower column, a longer language) only the name is cut, with an
   * ellipsis, and the key is never cut (T-822).
   */
  const KEY_LEAD = 12;
  const run = (id: string) => void commands.runCommand(id).catch(() => {});
  let menu: ContextMenu | undefined;
  const menuActions = $derived<MenuAction[]>(
    SHELF_TOOLS.filter((kind) => preferences.enabled(kind)).map((kind) => {
      const view = toolPresentation(kind);
      return { id: `tool.${kind}`, label: view.label(), icon: view.icon };
    }),
  );
  const menuEntries = $derived.by<MenuEntry[]>(() => {
    const entries: MenuEntry[] = [
      {
        kind: "item",
        id: "tool.history",
        label: m.native_history(),
        icon: toolPresentation("history").icon,
        hint: keysFor("tool.history") ?? undefined,
      },
      {
        kind: "item",
        id: "tool.downloads",
        label: m.native_downloads(),
        icon: toolPresentation("downloads").icon,
        hint: keysFor("tool.downloads") ?? undefined,
      },
      {
        kind: "item",
        id: "tool.bookmarks",
        label: m.native_bookmarks(),
        icon: toolPresentation("bookmarks").icon,
        hint: keysFor("tool.bookmarks") ?? undefined,
      },
      {
        kind: "item",
        id: "tool.reading_list",
        label: m.reading_list_title(),
        icon: toolPresentation("reading_list").icon,
      },
      { kind: "separator" },
    ];
    if (preferences.enabled("notes")) {
      entries.push({
        kind: "item",
        id: "browser.notes",
        label: m.native_show_all_notes(),
        icon: toolPresentation("notes").icon,
        hint: keysFor("browser.notes") ?? undefined,
      });
    }
    if (preferences.enabled("tasks")) {
      entries.push({
        kind: "item",
        id: "browser.tasks",
        label: m.native_show_all_tasks(),
        icon: toolPresentation("tasks").icon,
        hint: keysFor("browser.tasks") ?? undefined,
      });
    }
    entries.push({
      kind: "item",
      id: "browser.settings",
      label: m.native_settings_more(),
      icon: Settings02Icon,
      hint: keysFor("browser.settings") ?? undefined,
    });
    return entries;
  });
  function openMenu(event: MouseEvent) {
    event.preventDefault();
    menu?.open(event);
  }
</script>

{#snippet row(
  icon: typeof UserIcon,
  label: string,
  keys: string | null,
  step: number,
  onclick: () => void,
  current = false,
  badge = 0,
  state: ReturnType<typeof askStatus.state> = null,
)}
  <button
    type="button"
    role="menuitem"
    class="ui-menu-item shelf-item"
    style:--step={step}
    title={named(label, keys)}
    aria-label={glyphs ? spoken(label, state && askWords) : undefined}
    aria-current={current || undefined}
    {onclick}
  >
    <span class="ui-menu-icon shelf-icon-wrap"
      ><Icon {icon} size={16} />{#if badge > 0}<span class="shelf-badge" aria-hidden="true"
          >{badge > 99 ? "99+" : badge}</span
        >{/if}{#if state}<span class="ask-mark" data-ask={state} aria-hidden="true"
        ></span>{/if}</span
    >
    {#if !glyphs}<span class="shelf-text"
        ><span class="shelf-label">{label}</span>{#if keys}<span class="shelf-keys">{keys}</span
          >{/if}</span
      >{#if state}<span class="sr-only">{askWords}</span>{/if}{/if}
  </button>
{/snippet}

{#snippet me(size: number)}{#if face}<ProfileAvatar view={face} {size} />{:else}<span
      class="avatar"
      style:--size={`${size}px`}
      aria-hidden="true"
      ><Icon icon={UserIcon} size={Math.round(size * 0.58)} strokeWidth={1.8} /></span
    >{/if}{/snippet}

<!--
  The foot of the column is you: the profile this window browses as, opening
  onto what belongs to it, stacked on demand. A click opens the stack rising
  out of the avatar, nearest first, the way a stack opens from the Dock;
  nothing opens on hover. Its head is a switcher: you, which opens your
  profiles in Settings, and the others beside you, one click away, with a
  private window last. At rail width the stack is glyphs, each named by its
  tooltip.
-->
<div
  class="shelf"
  data-compact={compact}
  data-glyphs={glyphs}
  style:--key-lead={`${KEY_LEAD}px`}
  data-morph="profile"
  role="presentation"
  oncontextmenu={openMenu}
>
  <Disclosure
    label={spoken(name ? `${m.dock_tools()} — ${name}` : m.dock_tools(), askWords)}
    menu
    triggerClass={["case", tools.activeTool() !== null && "case-lit"].filter(Boolean).join(" ")}
    panelClass="shelf-stack sidebar-softens"
  >
    {#snippet trigger()}{#if face}<ProfileAvatar view={face} size={compact ? 36 : 40} />{:else}<Icon
          icon={UserIcon}
          size={compact ? 16 : 17}
          strokeWidth={1.7}
        />{/if}{#if ask}<span class="ask-mark" data-ask={ask} aria-hidden="true"
        ></span>{/if}{#if compact}<NoticePip />{/if}{/snippet}
    <div class="shelf-head" role="presentation" style:--step={headStep}>
      <button
        type="button"
        role="menuitem"
        class="ui-menu-item shelf-me"
        title={glyphs ? `${name} — ${m.browse_profile_settings()}` : m.browse_profile_settings()}
        aria-label={`${name} — ${m.browse_profile_settings()}`}
        onclick={() => run("settings.profiles")}
      >
        {@render me(glyphs ? 24 : 22)}
        {#if !glyphs}<span class="shelf-me-name">{name}</span>{/if}
      </button>
      {#if others.length > 0 || !privately}<div class="shelf-chips" role="presentation">
          {#each others as profile (profile.id)}
            <button
              type="button"
              role="menuitem"
              class="shelf-chip"
              title={profile.name}
              aria-label={m.profiles_menu_label({ name: profile.name })}
              onclick={() => void profiles.switchTo(profile.id)}
              ><ProfileAvatar view={drawn(profile)} size={20} /></button
            >
          {/each}
          {#if !privately}<button
              type="button"
              role="menuitem"
              class="shelf-chip shelf-private"
              data-after-others={others.length > 0 || undefined}
              data-aside={aside || undefined}
              title={named(privateLabel, keysFor("window.newPrivate"))}
              aria-label={privateLabel}
              onclick={() => run("window.newPrivate")}
              ><Icon icon={IncognitoIcon} size={16} strokeWidth={1.7} /></button
            >{/if}
        </div>{/if}
    </div>
    {#each groups as group, at (at)}
      {@const before = groups.slice(0, at).reduce((sum, earlier) => sum + earlier.length, 0)}
      <div class="shelf-rule" role="separator"></div>
      {#each group as kind, index (kind)}
        {@const view = toolPresentation(kind)}
        {@render row(
          view.icon,
          view.label(),
          keysFor(`tool.${kind}`),
          toolRows - before - index,
          () => pick(kind),
          tools.activeTool() === kind,
          kind === "reading_list" ? readingList.unreadCount() : 0,
          kind === ASK_TOOL ? ask : null,
        )}
      {/each}
    {/each}
    <div class="shelf-rule" role="separator"></div>
    {@render row(Settings02Icon, m.command_browser_settings(), keysFor("browser.settings"), 0, () =>
      run("browser.settings"),
    )}
  </Disclosure>
</div>
<ContextMenu
  bind:this={menu}
  label={m.dock_tools()}
  actions={menuActions}
  entries={menuEntries}
  onselect={run}
/>

<style>
  .shelf {
    --shelf-stagger: 22ms;

    position: relative;
    z-index: 20;
    flex: none;
  }

  /* You, at the head of the row: lit the way the current tab is, with light
     caught only along its top edge, and round where every kept site is
     square, so it reads as yours rather than as one more site. */
  .shelf :global(.case) {
    position: relative;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    margin-inline: 2px;
    border: 0;
    border-radius: var(--radius-capsule);
    background: var(--row-active);
    box-shadow: var(--shine-top);
    color: var(--color-label-secondary);
    cursor: default;
    transition:
      background-color var(--motion-fast) var(--ease-out),
      color var(--motion-fast) var(--ease-out),
      scale var(--motion-slow) var(--ease-spring);
  }

  .shelf :global(.case:hover),
  .shelf :global(.case[data-state="open"]),
  .shelf :global(.case.case-lit) {
    background: var(--row-pressed);
    color: var(--color-text);
  }

  .shelf :global(.case:active) {
    scale: 0.94;
    transition-duration: var(--motion-instant);
  }

  /* A chosen picture fills the lit circle; its light still catches the top. */
  .shelf :global(.case .profile-avatar) {
    pointer-events: none;
  }

  .shelf :global(.case:has(.profile-avatar)::after) {
    position: absolute;
    border-radius: inherit;
    box-shadow: var(--shine-top);
    content: "";
    inset: 0;
    pointer-events: none;
  }

  /* The account glyph where no picture has been chosen, small. */
  .avatar {
    display: grid;
    flex: none;
    width: var(--size);
    height: var(--size);
    border-radius: var(--radius-capsule);
    background: var(--row-active);
    box-shadow: var(--shine-top);
    color: var(--color-label-secondary);
    place-items: center;
  }

  /* The stack rises out of the case rather than dropping from it, and never
     past the window: a short one scrolls its rows instead. It is as wide as
     its longest row, up to the column's own width (T-784): anchored to the
     small case, it would otherwise shrink to its narrowest. Every row is one
     line, its name at the start and its key at the end; where they do not
     fit that width the name gives way, never the key (T-822). */
  .shelf :global(.shelf-stack) {
    top: auto;
    bottom: calc(100% + 8px);
    width: max-content;
    min-width: min(232px, calc(var(--sidebar-width, 320px) - 8px));
    max-height: calc(100vh - 120px);
    overflow-y: auto;
    overscroll-behavior: contain;
    transform-origin: bottom left;
    scale: 0.98;
    transition:
      opacity var(--motion-fast) var(--ease-smooth),
      scale var(--motion-fast) var(--ease-smooth),
      translate var(--motion-fast) var(--ease-smooth),
      visibility 0s linear var(--motion-fast);
  }

  /* Named beside a narrow rail, the stack keeps its own width and spills
     over whatever stands beside the rail. */
  .shelf[data-compact="true"][data-glyphs="false"] :global(.shelf-stack) {
    min-width: 232px;
    max-width: none;
  }

  .shelf :global(.shelf-stack[data-open="true"]) {
    scale: 1;
    transition:
      opacity var(--motion-base) var(--ease-smooth),
      scale var(--motion-page) var(--ease-smooth),
      translate var(--motion-page) var(--ease-smooth),
      visibility 0s;
  }

  .shelf :global(.shelf-stack:not([data-open="true"])) {
    translate: 0 6px;
  }

  /* Who you are, and who else you could be. */
  .shelf-head {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .shelf-me {
    flex: 1;
    min-width: 0;
    min-height: 34px;
    border: 0;
    background: transparent;
    font: inherit;
    text-align: start;
  }

  .shelf-me-name {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 600;
    letter-spacing: -0.005em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .shelf-chips {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    padding-inline-end: 2px;
  }

  .shelf-chip {
    display: grid;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--color-muted);
    cursor: default;
    outline: none;
    place-items: center;
    transition:
      background-color var(--motion-instant) var(--ease-smooth),
      color var(--motion-instant) var(--ease-smooth),
      scale var(--motion-base) var(--ease-spring);
  }

  .shelf-chip:hover,
  .shelf-chip:focus-visible {
    background: var(--row-active);
    color: var(--color-text);
  }

  .shelf-chip:focus-visible {
    box-shadow: inset 0 0 0 1.5px var(--color-text);
  }

  .shelf-chip:active {
    scale: 0.92;
    background: var(--row-pressed);
  }

  /* Open and set aside: lit, so the way back reads as a way back. */
  .shelf-private[data-aside] {
    background: var(--row-active);
    color: var(--color-accent);
  }

  /* A private window is not another of your profiles: a hairline keeps it
     apart from them. */
  .shelf-private[data-after-others] {
    position: relative;
    margin-inline-start: 7px;
  }

  .shelf-private[data-after-others]::before {
    position: absolute;
    width: 1px;
    height: 14px;
    background: var(--color-border);
    content: "";
    inset-inline-start: -5px;
  }

  .shelf :global(.shelf-item) {
    min-height: 32px;
    padding-block: 4px;
    width: 100%;
    border: 0;
    background: transparent;
    font: inherit;
    font-size: var(--text-body);
    text-align: start;
  }

  /* A row's words on one line: its name at the start, and its key clear of
     it at the row's end. A name too long for the stack is cut with an
     ellipsis (the row's tooltip has it whole); the key keeps its width. */
  .shelf-text {
    display: flex;
    flex: 1;
    align-items: baseline;
    column-gap: var(--key-lead);
    min-width: 0;
  }

  .shelf-label {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* A caption, not a keycap: the key belongs to the row and steps forward
     with it when the row is pointed at. */
  .shelf-keys {
    flex: none;
    margin-inline-start: auto;
    white-space: nowrap;
    color: var(--color-faint);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.02em;
    transition: color var(--motion-instant) var(--ease-smooth);
  }

  .shelf :global(.shelf-item:hover .shelf-keys),
  .shelf :global(.shelf-item:focus-visible .shelf-keys) {
    color: var(--color-muted);
  }

  .shelf :global(:is(.shelf-item, .shelf-me):hover),
  .shelf :global(:is(.shelf-item, .shelf-me):focus-visible) {
    outline: none;
    background: var(--row-active);
  }

  .shelf :global(:is(.shelf-item, .shelf-me):active) {
    background: var(--row-pressed);
  }

  .shelf :global(.shelf-item[aria-current="true"] .ui-menu-icon) {
    color: var(--color-accent);
  }

  /* Each row settles in behind the one below it, so the stack reads as
     unfolding from the case instead of arriving as a block. */
  .shelf :global(.shelf-stack[data-open="true"] :is(.shelf-item, .shelf-head)) {
    animation: shelf-item-in var(--motion-page) var(--ease-smooth) both;
    animation-delay: calc(var(--step) * var(--shelf-stagger));
  }

  /* stylelint-disable-next-line keyframes-name-pattern -- Svelte's global prefix. */
  @keyframes -global-shelf-item-in {
    from {
      opacity: 0;
      translate: 0 6px;
    }
  }

  .shelf-rule {
    height: 1px;
    margin: 4px var(--menu-item-inset);
    background: var(--color-border);
  }

  /* At rail width: a square plate like every other rail item, and a stack
     of glyphs just wide enough for them, you and the others first. */
  .shelf[data-compact="true"] :global(.case) {
    width: 36px;
    height: 36px;
    margin-inline: 0;
  }

  /* Centred on the 40px case: four points either side of it. The rail's marks
     and header lie behind it, so it is solid (DEC-065). */
  .shelf[data-glyphs="true"] :global(.shelf-stack) {
    background: var(--color-float);
    inset-inline-start: -4px;
    min-width: 0;
    width: 48px;
  }

  .shelf[data-glyphs="true"] .shelf-head,
  .shelf[data-glyphs="true"] .shelf-chips {
    flex-direction: column;
    gap: 2px;
    padding: 0;
  }

  .shelf[data-glyphs="true"] .shelf-me {
    flex: none;
    justify-content: center;
    width: 100%;
    padding-inline: 0;
  }

  .shelf[data-glyphs="true"] .shelf-chip {
    width: 36px;
    height: 32px;
    border-radius: calc(var(--radius-menu) - var(--menu-pad));
  }

  .shelf[data-glyphs="true"] .shelf-private[data-after-others] {
    margin: 7px 0 0;
  }

  .shelf[data-glyphs="true"] .shelf-private[data-after-others]::before {
    width: 14px;
    height: 1px;
    inset-block-start: -4px;
    inset-inline-start: 11px;
  }

  .shelf[data-glyphs="true"] :global(.shelf-item) {
    justify-content: center;
    padding-inline: 0;
  }

  @media (forced-colors: active) {
    .shelf :global(.case.case-lit) {
      border: 1px solid Highlight;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .shelf {
      --shelf-stagger: 0ms;
    }

    .shelf :global(.shelf-stack) {
      transition-delay: 0s;
    }
  }

  :global(:root[data-reduce-motion="true"]) .shelf {
    --shelf-stagger: 0ms;
  }

  .shelf-icon-wrap {
    position: relative;
  }

  /* The marks of ChatTabs: shapes as well as colour. Placed over the corner,
     so nothing moves when one comes or goes (DEC-022). */
  .shelf :global(.ask-mark) {
    position: absolute;
    z-index: 1;
    inline-size: 6px;
    block-size: 6px;
    border-radius: 50%;
    pointer-events: none;
  }

  .shelf :global(.case > .ask-mark) {
    inset-block-end: 1px;
    inset-inline-end: 1px;
  }

  .shelf-icon-wrap :global(.ask-mark) {
    inset-block-start: -2px;
    inset-inline-end: -3px;
  }

  .shelf :global(.ask-mark[data-ask="running"]) {
    background: var(--color-accent);
    animation: ask-answering 1.2s var(--ease-smooth) infinite;
  }

  .shelf :global(.ask-mark[data-ask="waiting"]) {
    box-shadow: inset 0 0 0 1.5px var(--color-warning);
  }

  .shelf :global(.ask-mark[data-ask="done"]) {
    background: var(--color-accent);
  }

  /* stylelint-disable-next-line keyframes-name-pattern -- Svelte's global prefix. */
  @keyframes -global-ask-answering {
    50% {
      opacity: 0.35;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .shelf :global(.ask-mark[data-ask="running"]) {
      animation: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) .shelf :global(.ask-mark[data-ask="running"]) {
    animation: none;
  }

  .shelf-badge {
    position: absolute;
    inset-block-start: -5px;
    inset-inline-end: -6px;
    min-inline-size: 14px;
    block-size: 14px;
    padding: 0 3px;
    border-radius: 999px;
    background: var(--color-accent);
    color: var(--color-surface);
    font-size: 9px;
    font-weight: 600;
    line-height: 14px;
    text-align: center;
    pointer-events: none;
  }

  :global(:root[data-reduce-motion="true"]) .shelf :global(.shelf-stack) {
    transition-delay: 0s;
  }
</style>
