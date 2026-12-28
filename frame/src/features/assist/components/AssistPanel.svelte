<script lang="ts">
  import { onMount, untrack, type Component, type Snippet } from "svelte";
  import type { ToolHostProps } from "$session/tool-drafts.svelte";
  import { askRequest, mailNotice, type AskRequest } from "$domain/ai";
  import { tabs } from "$domain/tabs";
  import { surface } from "$domain/surface";
  import { preferences } from "$domain/preferences";
  import * as toolHost from "$session/tools.svelte";
  import { commands } from "$shared/ipc/bindings";
  import { events } from "$shared/ipc/native-events";
  import * as m from "$shared/i18n/messages";
  import { isComposing } from "$shared/lib/keyboard";
  import IconButton from "$shared/ui/IconButton";
  import type { MenuEntry } from "$shared/ui/Menu";
  import type { AssistSession, MailApp } from "../lib/assist-session.svelte";
  import { acquire, handOff, release, releaseMoving } from "../lib/shared-session";
  import {
    Clock01Icon,
    Delete02Icon,
    PaintBoardIcon,
    PencilEdit02Icon,
    Settings02Icon,
  } from "../lib/icons";
  import ArchiveNotice from "./ArchiveNotice.svelte";
  import ChatTabs from "./ChatTabs.svelte";
  import Composer from "./Composer.svelte";
  import HistoryView from "./HistoryView.svelte";
  import MailNotice from "./MailNotice.svelte";
  import SessionStatus from "./SessionStatus.svelte";
  import SiteStyles from "./SiteStyles.svelte";
  import Thread from "./Thread.svelte";
  import "./assist-text-size.css";

  /**
   * The tool frame is the host's: the panel fills it with the thread and the
   * composer. The side panel lends the tools' frame; Ask in full lends its
   * page, which also takes a column beside the chat and a way back (T-793).
   */
  type Frame = Component<
    ToolHostProps & {
      caption?: boolean;
      scrolls?: boolean;
      actions?: Snippet;
      more?: MenuEntry[];
      moreLabel?: string;
      onmore?: (id: string) => void;
      closeLabel?: string;
      onexpand?: () => void;
      /** The page's column beside the chat, shown while it has room. */
      side?: Snippet;
      /** The page says whether it has room for the column. */
      onwide?: (wide: boolean) => void;
      footer?: Snippet;
      children?: Snippet;
    }
  >;
  let {
    Frame,
    layout = "panel",
    ...viewProps
  }: ToolHostProps & { Frame: Frame; layout?: "panel" | "page" } = $props();

  // The panel and the page share one session per profile, so switching
  // between them keeps the chat, its draft, its place and a running answer.
  let session = $state.raw<AssistSession | null>(null);
  $effect(() => {
    const owner = acquire(viewProps.profile);
    session = owner;
    if (layout === "page") return () => release(owner);
    const stays = () =>
      toolHost.activeTool() === "ai" && (tabs.profile()?.id ?? "unbound") === owner.profile;
    return () => releaseMoving(owner, stays);
  });

  /** The page, while it has room, keeps History open as a column beside the chat. */
  let wide = $state(false);
  const docked = $derived(layout === "page" && wide);

  /** Ask in full: the same chat on a page of its own; the panel closes once the page is shown. */
  function expand() {
    if (session) handOff(session);
    void surface.open("ask");
  }

  // The page turns back into the panel however that is asked for (its Side
  // panel button, Ask's shortcut, the dock): the chat goes along to it.
  $effect(() => {
    if (layout === "page" && toolHost.queuedTool() === "ai" && session) handOff(session);
  });
  // One conversation per Space; the tab in front is what the page chip offers.
  const space = $derived(tabs.activeSpaceId() ?? null);
  const active = $derived(tabs.activeId() ?? null);
  $effect(() => session?.follow(space, active));
  // A navigation changes what the page is, not whose conversation this is.
  const address = $derived(tabs.activeTab()?.url ?? null);
  $effect(() => {
    void address;
    session?.refresh();
  });
  $effect(() => {
    const urls = new Map(tabs.tabs().map((tab) => [tab.id, tab.url]));
    session?.forget((tab) => urls.get(tab));
  });
  // Work, Mail and Calendar have no website in front of them, so a chat there
  // sends no page until the person adds one (T-1316).
  $effect(() => {
    if (session) session.inMode = surface.isModePage(surface.currentPage());
  });

  let view = $state<"thread" | "history" | "styles">("thread");
  /** A Mail ask Rust refused until the person answers the notice for its AI app. */
  let held = $state.raw<{ request: AskRequest; app: MailApp } | null>(null);
  $effect(() => {
    void space;
    view = "thread";
    held = null;
  });

  // Mail hands over a preset and the ids of the mail it points at. The panel
  // takes it once its conversation is read; nothing of the mail itself is here.
  $effect(() => {
    const owner = session;
    if (!askRequest.pending() || !owner?.space || owner.loading || !owner.status) return;
    const request = untrack(() => askRequest.take());
    if (request) void startMail(owner, request);
  });

  async function startMail(owner: AssistSession, request: AskRequest) {
    view = "thread";
    held = null;
    const outcome = await owner.askMail(request);
    if (owner !== session || outcome.state !== "notice") return;
    if (mailNotice.needed(outcome.app.key)) held = { request, app: outcome.app };
  }

  /** The person's yes goes to Rust; only once Rust recorded it is the same ask sent again. */
  async function continueMail() {
    const waiting = held;
    const owner = session;
    if (!waiting || !owner) return;
    held = null;
    composer?.focus();
    if (!(await mailNotice.accept(waiting.app.key))) {
      if (owner === session) owner.notice = { reason: "unavailable" };
      return;
    }
    if (owner !== session) return;
    await startMail(owner, waiting.request);
  }

  /** Nothing is sent and the request is forgotten. */
  function cancelMail() {
    held = null;
    askRequest.clear();
    composer?.focus();
  }

  let composer = $state<ReturnType<typeof Composer>>();
  onMount(() => {
    let stop: (() => void) | null = null;
    let live = true;
    // Asking for the panel again, while it is open, goes to its field.
    void events.uiCommand
      .listen(({ payload }) => {
        if (payload !== "tool.ai") return;
        view = "thread";
        composer?.focus();
      })
      .then((off) => {
        if (live) stop = off;
        else off();
      });
    return () => {
      live = false;
      stop?.();
    };
  });

  /** A started Work opens in Work mode, on that Work. */
  async function openWork(work: string) {
    const current = session?.space;
    if (current) {
      const { environmentSession } = await import("$domain/work-environment");
      environmentSession(viewProps.profile, current)?.show(work);
    }
    void surface.open("work");
  }

  const empty = $derived(!session?.conversation.messages.length);
  // Beside the chat, History is already open: the menu does not offer it again.
  $effect(() => {
    if (docked && view === "history") view = "thread";
  });

  const entries = $derived([
    ...(docked
      ? []
      : [{ kind: "item" as const, id: "history", label: m.assist_history(), icon: Clock01Icon }]),
    {
      kind: "item" as const,
      id: "styles",
      label: m.assist_menu_styles(),
      icon: PaintBoardIcon,
      disabled: !session?.status?.page,
    },
    { kind: "item" as const, id: "models", label: m.assist_menu_models(), icon: Settings02Icon },
    { kind: "separator" as const },
    {
      kind: "item" as const,
      id: "delete",
      label: m.assist_menu_delete(),
      icon: Delete02Icon,
      danger: true,
      disabled: empty,
    },
  ]);

  function choose(id: string) {
    if (id === "history" || id === "styles") view = id;
    else if (id === "models") void commands.runCommand("settings.ai").catch(() => {});
    else if (id === "delete") {
      view = "thread";
      void session?.deleteCurrent();
    }
  }
</script>

<!-- Escape steps back from a sheet, then closes the panel; the composer takes it first to stop. -->
<svelte:window
  onkeydown={(event) => {
    if (event.key !== "Escape" || event.defaultPrevented || isComposing(event)) return;
    if (session?.picking) {
      event.preventDefault();
      session.cancelPick();
      return;
    }
    if (session?.sessionState.state === "working") {
      event.preventDefault();
      void session.globalStop();
      return;
    }
    if (view !== "thread") view = "thread";
    // The page is left by its own Back; Escape there never throws the chat away.
    else if (layout === "panel") viewProps.onclose();
  }}
/>

<div
  class="assist-host"
  data-assist
  data-assist-size={preferences.value("assist.font-size")}
  role="presentation"
>
  <Frame
    {...viewProps}
    caption={false}
    scrolls={false}
    more={entries}
    moreLabel={m.assist_more()}
    onmore={choose}
    closeLabel={m.assist_menu_close()}
    onexpand={layout === "panel" ? expand : undefined}
    onwide={(next: boolean) => (wide = next)}
    side={docked ? side : undefined}
  >
    {#snippet actions()}
      {#if !docked}<IconButton
          icon={Clock01Icon}
          label={m.assist_history()}
          active={view === "history"}
          onclick={() => (view = view === "history" ? "thread" : "history")}
        />{/if}
      <IconButton
        icon={PencilEdit02Icon}
        label={m.assist_new()}
        disabled={empty}
        onclick={() => {
          view = "thread";
          void session?.newConversation();
          composer?.focus();
        }}
      />
    {/snippet}
    {#if session}
      {#if view === "history"}<HistoryView {session} onback={() => (view = "thread")} />
      {:else if view === "styles"}<SiteStyles {session} onback={() => (view = "thread")} />
      {:else}
        <ChatTabs {session} />
        <SessionStatus {session} />
        <Thread
          {session}
          onwork={(work) => void openWork(work)}
          onhistory={() => (view = "history")}
          onexit={() => composer?.focus()}
          onexample={(draft) => {
            viewProps.edit({ draft });
            composer?.focus();
          }}
          showRecent={!docked}
        />
      {/if}
      <!-- Zero-height layers: a notice hangs over the end of the thread, so
           neither the thread nor the composer moves when it comes or goes. -->
      <div class="notice-layer"><ArchiveNotice {session} /></div>
      <div class="mail-layer">
        {#if held && view === "thread"}<div class="mail-card">
            <MailNotice app={held.app.name} oncontinue={continueMail} oncancel={cancelMail} />
          </div>{/if}
      </div>
    {/if}
    {#snippet footer()}
      {#if session}
        {#if session.queuedMessages.length > 0}
          <div class="queue-layer">
            <ul class="queue-strip" data-session-queue>
              {#each session.queuedMessages.slice(0, 5) as item, index (`${index}:${item}`)}
                <li class="queue-item">
                  <span class="queue-text">{item}</span>
                  <button
                    type="button"
                    class="queue-remove"
                    data-queue-remove={index}
                    aria-label={m.ask2_session_queue_remove()}
                    onclick={() => session?.removeQueuedMessage(index)}
                  >
                    ×
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
        <Composer
          {session}
          draft={viewProps.state.draft}
          ondraft={(draft) => viewProps.edit({ draft })}
          bind:this={composer}
        />
      {/if}
    {/snippet}
  </Frame>
</div>

{#snippet side()}
  {#if session}<HistoryView {session} docked onback={() => (view = "thread")} />{/if}
{/snippet}

<style>
  .assist-host {
    display: contents;
  }

  .notice-layer,
  .mail-layer {
    position: relative;
    z-index: 2;
    flex: none;
    block-size: 0;
  }

  .mail-card {
    position: absolute;
    inset-block-end: 10px;
    inset-inline: calc(12px + var(--assist-inset, 0px));
    border-radius: var(--radius-card);
    background: var(--color-float);
    box-shadow: var(--shadow-popover);
  }

  .queue-layer {
    position: relative;
    z-index: 2;
    flex: none;
    block-size: 0;
  }

  .queue-strip {
    position: absolute;
    inset-block-end: 6px;
    inset-inline: calc(12px + var(--assist-inset, 0px));
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 6px 8px;
    list-style: none;
    border-radius: var(--radius-card);
    background: var(--color-float);
    box-shadow: var(--shadow-popover);
  }

  .queue-item {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-caption);
    color: var(--color-ink-1);
  }

  .queue-text {
    flex: 1 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .queue-remove {
    flex: none;
    border: 0;
    background: transparent;
    color: var(--color-ink-2);
    cursor: pointer;
    padding: 0 4px;
    line-height: 1;
  }

  /* While one of the panel's menus is open, the column beside it steps back,
     as it does under the sidebar's own panels. */
  :global(.browser-sidebar:has(.assist-host [aria-expanded="true"]) [data-under-panel]) {
    opacity: 0.18;
  }
</style>
