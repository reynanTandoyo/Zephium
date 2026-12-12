<script lang="ts">
  import { untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { reducedMotion } from "$shared/lib/motion";
  import IconButton from "$shared/ui/IconButton";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import { Add01Icon, Cancel01Icon } from "../lib/icons";

  let { session }: { session: AssistSession } = $props();

  /** Rust keeps at most this many chats open; a further one is refused. */
  const LIMIT = 24;

  let list = $state<HTMLElement>();
  const atLimit = $derived(session.tabs.length >= LIMIT);
  const emptyChat = $derived(session.conversation.messages.length === 0);
  /** The tab Tab reaches: the shown chat, or the first one when none is shown. */
  const reachable = $derived(
    session.tabs.find((tab) => tab.id === session.activeChat)?.id ?? session.tabs[0]?.id,
  );

  function tabElements(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>('[role="tab"]') ?? [])];
  }

  /*
   * What can put the shown chat out of view: which chat is shown, which tabs
   * the strip holds, and the shown tab's title. A new chat joins the strip only
   * once Rust saved it, after it was already the shown one, so the tab list
   * counts as much as the shown id (T-783).
   */
  const placement = $derived.by(() => {
    const shown = session.tabs.find((tab) => tab.id === session.activeChat);
    return shown ? [shown.id, shown.title, ...session.tabs.map((tab) => tab.id)].join("\n") : "";
  });
  /** False until the strip first showed its chat: that first move is not animated. */
  let placed = false;

  // The shown chat is brought into view whenever it may have left it. Only the
  // strip scrolls: its height and the panel around it never change.
  $effect(() => {
    const host = list;
    if (!host) {
      placed = false;
      return;
    }
    if (!placement) return;
    untrack(() => {
      const id = session.activeChat;
      const chat = tabElements()
        .find((element) => element.dataset.tab === id)
        ?.closest<HTMLElement>(".chat");
      if (!chat) return;
      const box = host.getBoundingClientRect();
      const at = chat.getBoundingClientRect();
      const by =
        at.left < box.left ? at.left - box.left : at.right > box.right ? at.right - box.right : 0;
      if (by !== 0)
        host.scrollTo({
          left: host.scrollLeft + by,
          behavior: placed && !reducedMotion() ? "smooth" : "auto",
        });
      placed = true;
    });
  });

  /** Arrows and Home/End move focus; Enter or Space (the button's own click) selects; Delete closes. */
  function keydown(event: KeyboardEvent, id: string) {
    const all = tabElements();
    const at = all.findIndex((element) => element.dataset.tab === id);
    if (at === -1) return;
    const to =
      event.key === "ArrowRight"
        ? (at + 1) % all.length
        : event.key === "ArrowLeft"
          ? (at - 1 + all.length) % all.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? all.length - 1
              : -1;
    if (to !== -1) {
      event.preventDefault();
      all[to]?.focus();
      return;
    }
    if (event.key === "Delete") {
      event.preventDefault();
      // Focus leaves the tab before it goes, to its neighbour that stays.
      (all[at + 1] ?? all[at - 1])?.focus();
      void session.closeTab(id);
    }
  }
</script>

{#if session.tabs.length > 0}
  <div class="strip">
    <div
      class="tablist-owns"
      role="tablist"
      aria-label={m.ask2_tabs_label()}
      aria-owns={session.tabs.map((t) => `assist-tab-${t.id}`).join(" ") || undefined}
    ></div>
    <div class="list" bind:this={list}>
      {#each session.tabs as tab (tab.id)}
        {@const shown = tab.id === session.activeChat}
        <div class="chat" class:shown>
          <button
            type="button"
            role="tab"
            id={`assist-tab-${tab.id}`}
            class="tab"
            data-tab={tab.id}
            aria-selected={shown}
            tabindex={tab.id === reachable ? 0 : -1}
            onclick={() => void session.selectTab(tab.id)}
            onkeydown={(event) => keydown(event, tab.id)}
          >
            {#if tab.waiting}
              <span class="mark mark-waiting" aria-hidden="true"></span>
              <span class="sr-only">{m.ask2_tab_waiting()}</span>
            {:else if tab.running}
              <span class="mark mark-running" aria-hidden="true"></span>
              <span class="sr-only">{m.ask2_tab_running()}</span>
            {/if}
            <span class="title">{tab.title || m.ask2_tab_title_empty()}</span>
          </button>
          <IconButton
            icon={Cancel01Icon}
            label={m.ask2_tab_close()}
            size={12}
            buttonSize={22}
            onclick={() => void session.closeTab(tab.id)}
          />
        </div>
      {/each}
    </div>
    <IconButton
      icon={Add01Icon}
      label={atLimit ? m.ask2_tab_limit() : m.ask2_tab_new()}
      disabled={emptyChat || atLimit}
      class="new"
      onclick={() => void session.newConversation()}
    />
  </div>
{/if}

<style>
  /* One row of fixed height, always there, even with one chat or none. */
  .strip {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
    box-sizing: border-box;
    block-size: 36px;

    /* Ask in full centres its lane by this inset (T-793); 0 in the panel. */
    padding-inline: calc(12px + var(--assist-inset, 0px)) calc(8px + var(--assist-inset, 0px));
  }

  .tablist-owns {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .list {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: 1;
    min-inline-size: 0;
    block-size: 100%;
    overflow-x: auto;
    overscroll-behavior: contain;
    scrollbar-width: none;
  }

  .list::-webkit-scrollbar {
    display: none;
  }

  .chat {
    display: flex;
    align-items: center;
    flex: none;
    max-inline-size: 180px;
    min-inline-size: 0;
    border-radius: var(--radius-row);
    transition: background-color var(--motion-fast) var(--ease-out);
  }

  .chat:hover {
    background: var(--color-fill-hover);
  }

  .chat.shown {
    background: var(--row-active);
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 0 1 auto;
    min-inline-size: 0;
    block-size: 28px;
    padding: 0 2px 0 8px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-label);
    text-align: start;
    cursor: default;
  }

  .tab:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .chat.shown .tab {
    color: var(--color-text);
  }

  .title {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The marks are shapes as well as colour, so they read without it. */
  .mark {
    flex: none;
    inline-size: 6px;
    block-size: 6px;
    border-radius: 50%;
  }

  .mark-running {
    background: var(--color-accent);
    animation: chat-answering 1.2s var(--ease-smooth) infinite;
  }

  .mark-waiting {
    box-shadow: inset 0 0 0 1.5px var(--color-warning);
  }

  @keyframes chat-answering {
    50% {
      opacity: 0.35;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .mark-running {
      animation: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) .mark-running {
    animation: none;
  }
</style>
