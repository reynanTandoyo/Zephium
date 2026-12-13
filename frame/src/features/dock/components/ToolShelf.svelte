<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { onMount, tick } from "svelte";
  import { IncognitoIcon, Settings02Icon, UserIcon } from "@hugeicons/core-free-icons";
  import { commands } from "$shared/ipc/bindings";
  import * as tools from "$session/tools.svelte";
  import type { ToolKind } from "$session/tools.svelte";
  import { preferences } from "$domain/preferences";
  import { tabs } from "$domain/tabs";
  import { drawn, profiles } from "$domain/profiles";
  import Disclosure from "$shared/ui/Disclosure";
  import Icon from "$shared/ui/Icon";
  import ProfileAvatar from "$shared/ui/ProfileAvatar";
  import { ASK_TOOL, RECORD_TOOLS, SHELF_TOOLS, toolPresentation } from "../lib/dock-tools";
  import NoticePip from "./NoticePip.svelte";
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
  ]);
  const groups = $derived([shelf, RECORD_TOOLS].filter((group) => group.length > 0));
  // Rows settle in nearest the case first, so each counts from the bottom:
  // Settings, the tools, then who you are.
  const toolRows = $derived(groups.reduce((sum, group) => sum + group.length, 0));
  const headStep = $derived(toolRows + 1);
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

  /** How far a key stands clear of its name when both share a line. */
  const KEY_LEAD = 24;
  let shelfRoot = $state<HTMLElement>();
  /**
   * The stack may not grow past the column: the page is a native view laid
   * over the chrome (stage.rs raises the chrome only for a hidden sidebar's
   * card), so anything wider would vanish beneath it.
   * Where any row's name and key do not fit side by side within that width,
   * every row sets its key under its name instead, so no name is cut and the
   * rows keep one rhythm (T-784).
   */
  let stacked = $state(false);
  /**
   * The tallest row's words when stacked. Every stacked row takes that
   * height, so a name that has to wrap in the narrowest column (Spanish,
   * French, Portuguese) does not leave its row taller than the rest.
   */
  let words = $state(0);

  /** Whether every row's name and key fit side by side in the widest stack. */
  function fitsInline(stack: HTMLElement) {
    const limit = Number.parseFloat(getComputedStyle(stack).maxWidth);
    if (!Number.isFinite(limit)) return true;
    return [...stack.querySelectorAll<HTMLElement>(".shelf-text")].every((text) => {
      // The row's own chrome (padding, icon, gap) is the same in both
      // layouts, so the room for its words follows from the stack's limit.
      const room = limit - stack.offsetWidth + text.offsetWidth;
      const label = text.querySelector<HTMLElement>(".shelf-label")?.offsetWidth ?? 0;
      const keys = text.querySelector<HTMLElement>(".shelf-keys");
      return label + (keys ? KEY_LEAD + keys.offsetWidth : 0) <= room;
    });
  }

  function measure() {
    const stack = shelfRoot?.querySelector<HTMLElement>(".shelf-stack");
    stacked = !glyphs && !!stack && !fitsInline(stack);
    // The rows' words are read in the layout just chosen, once it is drawn.
    void tick().then(() => {
      words =
        stacked && stack
          ? Math.max(
              0,
              ...[...stack.querySelectorAll<HTMLElement>(".shelf-text")].map(
                (text) => text.offsetHeight,
              ),
            )
          : 0;
    });
  }

  // Names and keys measure at their natural width in either layout, so the
  // choice holds still once made. A new row or key measures at once; a new
  // language, type size or column width on the next frame, outside the
  // observer's own pass (whose layout the choice changes); and opening
  // measures again, so the stack always opens in its final shape.
  $effect(() => {
    void groups;
    void keymap.all();
    if (glyphs) {
      stacked = false;
      return;
    }
    const stack = shelfRoot?.querySelector<HTMLElement>(".shelf-stack");
    if (!stack) return;
    measure();
    let frame = 0;
    const watch = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(measure);
    });
    watch.observe(stack);
    for (const part of stack.querySelectorAll(".shelf-label, .shelf-keys")) watch.observe(part);
    return () => {
      watch.disconnect();
      cancelAnimationFrame(frame);
    };
  });
  const run = (id: string) => void commands.runCommand(id).catch(() => {});
  // The full native menu stays one gesture away, where a Mac user reaches for
  // everything else a control can do.
  function nativeMenu(event: MouseEvent) {
    event.preventDefault();
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    void commands.toolsMenuPopup(rect.left, rect.top);
  }
</script>

{#snippet row(
  icon: typeof UserIcon,
  label: string,
  keys: string | null,
  step: number,
  onclick: () => void,
  current = false,
)}
  <button
    type="button"
    role="menuitem"
    class="ui-menu-item shelf-item"
    style:--step={step}
    title={glyphs ? named(label, keys) : undefined}
    aria-label={glyphs ? label : undefined}
    aria-current={current || undefined}
    {onclick}
  >
    <span class="ui-menu-icon"><Icon {icon} size={16} /></span>
    {#if !glyphs}<span class="shelf-text"
        ><span class="shelf-label">{label}</span>{#if keys}<span class="shelf-keys">{keys}</span
          >{/if}</span
      >{/if}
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
  bind:this={shelfRoot}
  class="shelf"
  data-compact={compact}
  data-glyphs={glyphs}
  data-stacked={stacked}
  style:--key-lead={`${KEY_LEAD}px`}
  style:--shelf-words={`${words}px`}
  data-morph="profile"
  role="presentation"
  oncontextmenu={nativeMenu}
>
  <Disclosure
    label={name ? `${m.dock_tools()} — ${name}` : m.dock_tools()}
    menu
    triggerClass={["case", tools.activeTool() !== null && "case-lit"].filter(Boolean).join(" ")}
    panelClass="shelf-stack sidebar-softens"
    onopen={measure}
  >
    {#snippet trigger()}{#if face}<ProfileAvatar view={face} size={compact ? 36 : 40} />{:else}<Icon
          icon={UserIcon}
          size={compact ? 16 : 17}
          strokeWidth={1.7}
        />{/if}{#if compact}<NoticePip />{/if}{/snippet}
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
        )}
      {/each}
    {/each}
    <div class="shelf-rule" role="separator"></div>
    {@render row(Settings02Icon, m.command_browser_settings(), keysFor("browser.settings"), 0, () =>
      run("browser.settings"),
    )}
  </Disclosure>
</div>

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
     small case, it would otherwise shrink to its narrowest. Where a row's
     name and key do not fit that width side by side, the rows stack them. */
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

  /* A row's words: its name, and its key clear of it at the row's end. Both
     keep their natural width, so a row never cuts either (T-784). */
  .shelf-text {
    display: flex;
    flex: 1;
    align-items: baseline;
    column-gap: var(--key-lead);
    min-width: 0;
  }

  .shelf-label {
    flex: none;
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

  /* Too narrow a column for a name and its key side by side: every row sets
     its key under its name, at the same edge, and every row keeps the same
     height whether or not it has a key. A name longer than the column itself
     wraps rather than being cut, and every row takes the height of the
     tallest row's words, so the rows keep one rhythm. */
  .shelf[data-stacked="true"] :global(.shelf-item) {
    min-height: max(44px, calc(var(--shelf-words, 0px) + 8px));
  }

  .shelf[data-stacked="true"] .shelf-text {
    flex-direction: column;
    align-items: flex-start;
    row-gap: 1px;
  }

  .shelf[data-stacked="true"] .shelf-label {
    max-width: 100%;
    overflow-wrap: anywhere;
    white-space: normal;
  }

  .shelf[data-stacked="true"] .shelf-keys {
    margin-inline-start: 0;
    line-height: 16px;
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

  :global(:root[data-reduce-motion="true"]) .shelf :global(.shelf-stack) {
    transition-delay: 0s;
  }
</style>
