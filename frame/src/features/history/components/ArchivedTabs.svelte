<script lang="ts">
  import { Cancel01Icon, Globe02Icon } from "@hugeicons/core-free-icons";
  import { favicons } from "$domain/favicons";
  import { commands, type ArchivedTabView } from "$shared/ipc/bindings";
  import { observe } from "$shared/lib/observe";
  import * as m from "$shared/i18n/messages";
  import FavIcon from "$shared/ui/FavIcon";
  import Icon from "$shared/ui/Icon";
  import SearchField from "$shared/ui/SearchField";

  let { profile }: { profile: string } = $props();

  const LIMIT = 50;
  const DEADLINE_MS = 4000;

  let items = $state.raw<ArchivedTabView[]>([]);
  let query = $state("");
  let loaded = $state(false);
  let revision = $state(0);

  $effect(() => {
    const owner = profile;
    const search = query.trim();
    void revision;
    const request = new AbortController();
    void (async () => {
      const seen = await observe(
        commands.archiveCall(owner, { kind: "list", query: search, limit: LIMIT }),
        DEADLINE_MS,
        request.signal,
      );
      if (seen.state === "received" && seen.value.kind === "list") {
        items = seen.value.items;
        loaded = true;
      }
    })();
    return () => request.abort();
  });

  function hostOf(raw: string): string {
    try {
      return new URL(raw).host || raw;
    } catch {
      return raw;
    }
  }

  function ageLabel(archivedAtMs: string): string {
    const ts = Number(archivedAtMs);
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

  async function restore(id: string) {
    const res = await commands.archiveCall(profile, { kind: "restore", id });
    if (res.kind === "restored") {
      items = items.filter((item) => item.id !== id);
    }
  }

  async function remove(id: string) {
    const res = await commands.archiveCall(profile, { kind: "remove", id });
    if (res.kind === "removed") {
      items = items.filter((item) => item.id !== id);
    }
  }

  async function clearAll() {
    const res = await commands.archiveCall(profile, { kind: "clear" });
    if (res.kind === "cleared") {
      items = [];
      query = "";
      revision += 1;
    }
  }
</script>

{#if loaded && (items.length > 0 || query.trim().length > 0)}
  <section class="archived" aria-labelledby="archived-tabs-title">
    <div class="header">
      <h2 id="archived-tabs-title">{m.history_archived_tabs()}</h2>
      {#if items.length > 0}
        <button type="button" class="clear-btn" onclick={() => void clearAll()}>
          {m.history_archived_clear()}
        </button>
      {/if}
    </div>
    <div class="search">
      <SearchField
        label={m.history_archived_search()}
        placeholder={m.history_archived_search()}
        size="chrome"
        value={query}
        oninput={(value) => {
          query = value;
        }}
      />
    </div>
    {#if items.length > 0}
      <ul>
        {#each items as tab (tab.id)}
          {@const site = favicons.mark(tab.icon, tab.url)}
          <li>
            <button
              type="button"
              class="row"
              onclick={() => void restore(tab.id)}
              title={m.history_archived_restore()}
            >
              <FavIcon
                image={site?.image ?? null}
                tone={site?.tone}
                size={16}
                lit
                fallback={Globe02Icon}
              />
              <span class="meta">
                <span class="title">{tab.title || tab.url}</span>
                <span class="sub">
                  <span class="host">{hostOf(tab.url)}</span>
                  {#if ageLabel(tab.archived_at)}
                    <span class="age">{ageLabel(tab.archived_at)}</span>
                  {/if}
                </span>
              </span>
            </button>
            <button
              type="button"
              class="remove"
              aria-label={m.history_archived_remove()}
              onclick={() => void remove(tab.id)}
            >
              <Icon icon={Cancel01Icon} size={14} />
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="empty">{m.history_no_matches()}</p>
    {/if}
  </section>
{/if}

<style>
  .archived {
    flex: none;
    padding: 8px 8px 6px;
    border-block-end: 1px solid var(--color-border);
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 0 10px 6px;
  }

  h2 {
    margin: 0;
    font-size: var(--text-label);
    font-weight: 550;
    letter-spacing: 0.01em;
    color: var(--color-muted);
  }

  .clear-btn {
    border: 0;
    padding: 2px 6px;
    border-radius: var(--radius-row);
    background: none;
    color: var(--color-muted);
    font-size: var(--text-caption);
    cursor: default;
  }

  .clear-btn:hover,
  .clear-btn:focus-visible {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .search {
    padding: 0 6px 6px;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    max-block-size: 240px;
    overflow-y: auto;
  }

  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 28px;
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
    min-block-size: 40px;
    padding: 4px 10px;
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

  .remove {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    inline-size: 26px;
    block-size: 26px;
    border: 0;
    border-radius: var(--radius-row);
    background: none;
    color: var(--color-muted);
    cursor: default;
    opacity: 0.7;
  }

  .remove:hover,
  .remove:focus-visible {
    opacity: 1;
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .empty {
    margin: 0;
    padding: 8px 10px;
    font-size: var(--text-caption);
    color: var(--color-muted);
  }

  @media (prefers-reduced-motion: reduce) {
    .row {
      transition: none;
    }
  }
</style>
