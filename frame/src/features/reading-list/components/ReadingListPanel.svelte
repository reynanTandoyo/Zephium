<script lang="ts">
  import {
    BookOpen01Icon,
    Cancel01Icon,
    CheckmarkCircle02Icon,
    Globe02Icon,
  } from "@hugeicons/core-free-icons";
  import { favicons } from "$domain/favicons";
  import { commands, type ReadingListItemView } from "$shared/ipc/bindings";
  import { followEvent } from "$shared/ipc/follow-event";
  import { events } from "$shared/ipc/native-events";
  import Button from "$shared/ui/Button";
  import EmptyState from "$shared/ui/EmptyState";
  import FavIcon from "$shared/ui/FavIcon";
  import Icon from "$shared/ui/Icon";
  import * as m from "$shared/i18n/messages";
  import { readingList } from "$domain/reading-list";

  let { profile, query = "" }: { profile: string; query?: string } = $props();

  let filter = $state<"unread" | "all">("unread");

  $effect(() => {
    void readingList.refresh(profile);
  });

  // The AI changed the list while the panel is open.
  $effect(() => {
    const owner = profile;
    return followEvent(
      () => events.savedChanged,
      ({ list }) => {
        if (list === "reading_list") void readingList.refresh(owner);
      },
    );
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return readingList.items().filter((item) => {
      if (filter === "unread" && item.read_at !== null) return false;
      if (q && !item.title.toLowerCase().includes(q) && !item.url.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  });

  function hostOf(raw: string): string {
    try {
      return new URL(raw).host || raw;
    } catch {
      return raw;
    }
  }

  function ageLabel(addedAtMs: string): string {
    const ts = Number(addedAtMs);
    if (!Number.isFinite(ts) || ts <= 0) return "";
    const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
    if (diffSec < 60) return m.archive_age_now();
    const mins = Math.floor(diffSec / 60);
    if (mins < 60) return m.archive_age_minutes({ count: String(mins) });
    const hours = Math.floor(mins / 60);
    if (hours < 24) return m.archive_age_hours({ count: String(hours) });
    const days = Math.floor(hours / 24);
    return m.archive_age_days({ count: String(days) });
  }

  async function openItem(item: ReadingListItemView) {
    void commands.browserOpenUrl(item.url, true);
    if (item.read_at === null) {
      await readingList.markRead(profile, item.id, true);
    }
  }
</script>

<div class="reading-list">
  <div class="tabs" role="tablist" aria-label={m.reading_list_title()}>
    <button
      type="button"
      role="tab"
      aria-selected={filter === "unread"}
      class:active={filter === "unread"}
      onclick={() => (filter = "unread")}
    >
      {m.reading_list_filter_unread()}
      {#if readingList.unreadCount() > 0}
        <span class="count">{readingList.unreadCount()}</span>
      {/if}
    </button>
    <button
      type="button"
      role="tab"
      aria-selected={filter === "all"}
      class:active={filter === "all"}
      onclick={() => (filter = "all")}
    >
      {m.reading_list_filter_all()}
    </button>
  </div>

  {#if readingList.error()}
    <EmptyState
      title={m.reading_list_unavailable()}
      description={m.reading_list_unavailable_help()}
    >
      {#snippet icon()}<Icon icon={BookOpen01Icon} size={22} />{/snippet}
      {#snippet action()}
        <Button size="compact" onclick={() => void readingList.refresh(profile)}>
          {m.surface_retry()}
        </Button>
      {/snippet}
    </EmptyState>
  {:else if filtered.length === 0}
    <EmptyState
      title={filter === "unread" ? m.reading_list_empty_unread() : m.reading_list_empty()}
      description={m.reading_list_empty_help()}
    >
      {#snippet icon()}<Icon icon={BookOpen01Icon} size={22} />{/snippet}
    </EmptyState>
  {:else}
    <ul>
      {#each filtered as item (item.id)}
        {@const site = favicons.mark(item.icon, item.url)}
        <li class:read={item.read_at !== null}>
          <button type="button" class="row" onclick={() => void openItem(item)}>
            <FavIcon
              image={site?.image ?? null}
              tone={site?.tone}
              size={16}
              lit
              fallback={Globe02Icon}
            />
            <span class="meta">
              <span class="title">{item.title || item.url}</span>
              <span class="sub">
                <span class="host">{hostOf(item.url)}</span>
                {#if ageLabel(item.added_at)}
                  <span class="age">{ageLabel(item.added_at)}</span>
                {/if}
              </span>
            </span>
          </button>
          <button
            type="button"
            class="action"
            aria-label={item.read_at === null
              ? m.reading_list_mark_read()
              : m.reading_list_mark_unread()}
            onclick={() => void readingList.markRead(profile, item.id, item.read_at === null)}
          >
            <Icon icon={CheckmarkCircle02Icon} size={14} />
          </button>
          <button
            type="button"
            class="action"
            aria-label={m.reading_list_remove()}
            onclick={() => void readingList.remove(profile, item.id)}
          >
            <Icon icon={Cancel01Icon} size={14} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .reading-list {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }

  .tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
    padding: 4px 10px 8px;
    border-block-end: 1px solid var(--color-border);
  }

  .tabs button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    block-size: 28px;
    border: 0;
    border-radius: var(--radius-row);
    background: none;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-label);
    cursor: default;
  }

  .tabs button.active {
    background: var(--row-active);
    color: var(--color-text);
    font-weight: 550;
  }

  .count {
    font-size: var(--text-caption);
    color: var(--color-muted);
  }

  ul {
    margin: 0;
    padding: 6px 8px;
    list-style: none;
    flex: 1;
    overflow-y: auto;
  }

  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 26px 26px;
    align-items: center;
    gap: 2px;
  }

  .row {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr);
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    width: 100%;
    min-block-size: 42px;
    padding: 4px 8px;
    border: 0;
    border-radius: var(--radius-row);
    background: none;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    text-align: start;
    cursor: default;
    transition: background-color var(--motion-instant) var(--ease-smooth);
  }

  .row:hover,
  .row:focus-visible {
    background: var(--row-active);
  }

  .meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1px;
  }

  .title {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  li.read .title {
    color: var(--color-muted);
  }

  .sub {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-caption);
    color: var(--color-muted);
    min-width: 0;
  }

  .host {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .age {
    flex: none;
  }

  .action {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    inline-size: 24px;
    block-size: 24px;
    border: 0;
    border-radius: var(--radius-row);
    background: none;
    color: var(--color-muted);
    cursor: default;
    opacity: 0.7;
  }

  .action:hover,
  .action:focus-visible {
    opacity: 1;
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  @media (prefers-reduced-motion: reduce) {
    .row {
      transition: none;
    }
  }
</style>
