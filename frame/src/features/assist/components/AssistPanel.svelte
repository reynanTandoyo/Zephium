<script lang="ts">
  import { onMount, untrack, type Component, type Snippet } from "svelte";
  import type { ToolHostProps } from "$session/tool-drafts.svelte";
  import { askRequest, mailNotice, type AskRequest } from "$domain/ai";
  import { tabs } from "$domain/tabs";
  import { surface } from "$domain/surface";
  import { commands } from "$shared/ipc/bindings";
  import { events } from "$shared/ipc/native-events";
  import * as m from "$shared/i18n/messages";
  import { isComposing } from "$shared/lib/keyboard";
  import IconButton from "$shared/ui/IconButton";
  import type { MenuEntry } from "$shared/ui/Menu";
  import { AssistSession, type MailApp } from "../lib/assist-session.svelte";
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

  /** The tool frame is the host's: the panel fills it with the thread and the composer. */
  type Frame = Component<
    ToolHostProps & {
      caption?: boolean;
      scrolls?: boolean;
      actions?: Snippet;
      more?: MenuEntry[];
      moreLabel?: string;
      onmore?: (id: string) => void;
      closeLabel?: string;
      footer?: Snippet;
      children?: Snippet;
    }
  >;
  let { Frame, ...viewProps }: ToolHostProps & { Frame: Frame } = $props();

  let session = $state.raw<AssistSession | null>(null);
  $effect(() => {
    const owner = new AssistSession(viewProps.profile);
    session = owner;
    void owner.start();
    return () => owner.dispose();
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
  const entries = $derived([
    { kind: "item" as const, id: "history", label: m.assist_history(), icon: Clock01Icon },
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
    else viewProps.onclose();
  }}
/>

<div class="assist-host" data-assist role="presentation">
  <Frame
    {...viewProps}
    caption={false}
    scrolls={false}
    more={entries}
    moreLabel={m.assist_more()}
    onmore={choose}
    closeLabel={m.assist_menu_close()}
  >
    {#snippet actions()}
      <IconButton
        icon={Clock01Icon}
        label={m.assist_history()}
        active={view === "history"}
        onclick={() => (view = view === "history" ? "thread" : "history")}
      />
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
    inset-inline: 12px;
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
    inset-inline: 12px;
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
