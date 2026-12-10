<!--
  Calendar search (T-717): a field in the toolbar that asks the backend for
  events in every visible calendar by title, notes, place or people. The
  results hang under the field over the page, so nothing in the toolbar or
  the grid moves (DEC-022). Choosing one goes to its day and shows it.
-->
<script lang="ts">
  import { calendar, eventOpen, linkOf, parseCalendarTime } from "$domain/calendar";
  import type { CalendarOccurrenceV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import SearchField from "$shared/ui/SearchField";

  /** How long typing pauses before the backend is asked. */
  const PAUSE_MS = 250;
  const MAX_QUERY = 200;

  let query = $state("");
  let results = $state.raw<readonly CalendarOccurrenceV1[]>([]);
  let phase = $state<"idle" | "loading" | "ready" | "failed">("idle");
  let open = $state(false);
  let active = $state(-1);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;
  const uid = $props.id();

  const colorOf = (id: string) =>
    calendar.calendars().find((entry) => entry.id === id)?.color ?? "var(--color-accent)";

  function whenText(occurrence: CalendarOccurrenceV1) {
    const at = parseCalendarTime(occurrence.start);
    if (!at) return "";
    return occurrence.all_day
      ? at.toLocaleDateString(undefined, { dateStyle: "medium" })
      : at.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  }

  async function run(text: string) {
    const mine = ++seq;
    const words = text.trim().slice(0, MAX_QUERY);
    if (!words) {
      results = [];
      phase = "idle";
      return;
    }
    phase = "loading";
    const outcome = await calendar.search(words);
    if (mine !== seq) return;
    if (outcome.ok) {
      results = outcome.value.occurrences;
      phase = "ready";
    } else {
      results = [];
      phase = "failed";
    }
    active = results.length ? 0 : -1;
  }

  function oninput(value: string) {
    query = value;
    open = true;
    clearTimeout(timer);
    timer = setTimeout(() => void run(value), PAUSE_MS);
  }

  function choose(occurrence: CalendarOccurrenceV1) {
    open = false;
    eventOpen.request(linkOf(occurrence));
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      open = false;
    } else if (event.key === "ArrowDown" && results.length) {
      event.preventDefault();
      open = true;
      active = (active + 1) % results.length;
    } else if (event.key === "ArrowUp" && results.length) {
      event.preventDefault();
      active = (active - 1 + results.length) % results.length;
    } else if (event.key === "Enter" && open && results[active]) {
      event.preventDefault();
      choose(results[active]!);
    }
  }

  $effect(() => () => clearTimeout(timer));

  /** Keys and focus for the whole box: the field and its results. */
  function listen(box: HTMLElement) {
    const focusout = (event: FocusEvent) => {
      const next = event.relatedTarget as Node | null;
      if (!next || !box.contains(next)) open = false;
    };
    const focusin = () => {
      if (query.trim()) open = true;
    };
    box.addEventListener("keydown", onkeydown);
    box.addEventListener("focusout", focusout);
    box.addEventListener("focusin", focusin);
    return {
      destroy() {
        box.removeEventListener("keydown", onkeydown);
        box.removeEventListener("focusout", focusout);
        box.removeEventListener("focusin", focusin);
      },
    };
  }
</script>

<div class="event-search" use:listen>
  <SearchField
    label={m.calendar_search()}
    placeholder={m.calendar_search()}
    value={query}
    {oninput}
  />
  {#if open && query.trim()}
    <div
      class="results"
      id={`${uid}-results`}
      role="listbox"
      aria-label={m.calendar_search_results()}
    >
      {#if phase === "loading" && results.length === 0}
        <p class="note" role="status">{m.calendar_loading()}</p>
      {:else if phase === "failed"}
        <p class="note" role="alert">{m.calendar_search_failed()}</p>
      {:else if phase === "ready" && results.length === 0}
        <p class="note" role="status">{m.calendar_search_none()}</p>
      {/if}
      {#each results as occurrence, index (`${occurrence.calendar_id}/${occurrence.uid}/${occurrence.start}`)}
        <button
          type="button"
          class="result"
          role="option"
          aria-selected={index === active}
          tabindex="-1"
          onpointerdown={(event) => {
            event.preventDefault();
            choose(occurrence);
          }}
          onpointerenter={() => (active = index)}
        >
          <span class="dot" style:background={colorOf(occurrence.calendar_id)}></span>
          <span class="title">{occurrence.summary || m.calendar_untitled()}</span>
          <span class="when">{whenText(occurrence)}</span>
          {#if occurrence.location}<span class="place">{occurrence.location}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .event-search {
    position: relative;
    inline-size: min(240px, 100%);
  }

  .results {
    position: absolute;
    z-index: 30;
    inset-block-start: calc(100% + 4px);
    inset-inline: 0;
    box-sizing: border-box;
    min-inline-size: 280px;
    max-block-size: min(420px, 60vh);
    overflow: auto;
    padding: 4px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
  }

  .note {
    margin: 0;
    padding: 8px 10px;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .result {
    display: grid;
    grid-template-columns: 8px minmax(0, 1fr);
    column-gap: 8px;
    align-items: center;
    inline-size: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .result[aria-selected="true"] {
    background: var(--color-fill-hover);
  }

  .dot {
    inline-size: 8px;
    block-size: 8px;
    border-radius: 50%;
  }

  .title {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .when,
  .place {
    grid-column: 2;
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-label);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
