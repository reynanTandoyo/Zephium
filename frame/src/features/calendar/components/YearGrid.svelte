<!--
  The Year view (T-720): the twelve months of the anchor's year as small
  grids. A day with events carries a dot; choosing a day opens it in the Day
  view, choosing a month's name opens that month.
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import {
    addDays,
    dayKey,
    dayNumber,
    monthGrid,
    sameDay,
    type PlacedEvent,
  } from "$domain/calendar";
  import { dayOfMonth, dayTitle, monthTitle, weekdayShort } from "../lib/format";
  import { isRedDay } from "../lib/holidays.svelte";

  /** A long event marks at most this many days, so one huge span costs little. */
  const MAX_MARKED_DAYS = 400;

  let {
    year,
    firstDay,
    events,
    onpickday,
    onpickmonth,
  }: {
    /** Any day in the year to show. */
    year: Date;
    firstDay: number;
    events: readonly PlacedEvent[];
    onpickday: (day: Date) => void;
    onpickmonth: (month: Date) => void;
  } = $props();

  const months = $derived(
    Array.from({ length: 12 }, (_, index) => new Date(year.getFullYear(), index, 1)),
  );

  /** Days that have at least one event, by day key. */
  const busy = $derived.by(() => {
    // A plain map: built once per change of events, never changed in place.
    const keys: Record<string, true> = {};
    for (const event of events) {
      const last = event.allDay ? addDays(event.end, -1) : event.end;
      let day = new Date(event.start.getFullYear(), event.start.getMonth(), event.start.getDate());
      const end = dayNumber(last);
      for (let step = 0; step < MAX_MARKED_DAYS && dayNumber(day) <= end; step += 1) {
        keys[dayKey(day)] = true;
        day = addDays(day, 1);
      }
    }
    return keys;
  });

  const today = new Date();
</script>

<div class="year" role="region" aria-label={m.calendar_view_year()}>
  <div class="months">
    {#each months as month (month.getMonth())}
      {@const grid = monthGrid(month, firstDay, 6)}
      <section class="month" aria-label={monthTitle(month)}>
        <button type="button" class="month-name" onclick={() => onpickmonth(month)}>
          {monthTitle(month)}
        </button>
        <div class="days">
          {#each grid.slice(0, 7) as day (dayKey(day))}
            <span class="weekday" aria-hidden="true">{weekdayShort(day).slice(0, 2)}</span>
          {/each}
          {#each grid as day (dayKey(day))}
            {#if day.getMonth() === month.getMonth()}
              <button
                type="button"
                class="day"
                aria-label={busy[dayKey(day)]
                  ? m.calendar_year_day_busy({ day: dayTitle(day) })
                  : dayTitle(day)}
                aria-current={sameDay(day, today) ? "date" : undefined}
                data-red={isRedDay(day) || undefined}
                data-busy={busy[dayKey(day)] || undefined}
                onclick={() => onpickday(day)}>{dayOfMonth(day)}</button
              >
            {:else}
              <span class="day blank" aria-hidden="true"></span>
            {/if}
          {/each}
        </div>
      </section>
    {/each}
  </div>
</div>

<style>
  .year {
    block-size: 100%;
    overflow: auto;
    container-type: inline-size;
  }

  /* Always full rows of months (T-1222): four, three, two or one beside each
     other, and the rows share the height, so no half-empty row is left. */
  .months {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    grid-auto-rows: minmax(224px, 1fr);
    gap: 16px 28px;
    min-block-size: 100%;
    box-sizing: border-box;
    padding: 8px 16px 16px;
  }

  @container (max-width: 920px) {
    .months {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }

  @container (max-width: 640px) {
    .months {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @container (max-width: 420px) {
    .months {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .month {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-inline-size: 0;
  }

  .month-name {
    margin: 0 0 4px;
    padding: 2px 4px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .month-name:hover {
    background: var(--color-fill-hover);
  }

  .days {
    display: grid;
    flex: 1;
    grid-template-rows: auto repeat(6, minmax(26px, 1fr));
    grid-template-columns: repeat(7, 1fr);
    align-self: stretch;
    gap: 1px;
  }

  .weekday {
    color: var(--color-muted);
    font-size: var(--text-label);
    text-align: center;
  }

  .day {
    position: relative;
    place-self: center;
    inline-size: min(100%, 32px);
    block-size: min(100%, 32px);
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }

  .day:hover {
    background: var(--color-fill-hover);
  }

  .day[data-red] {
    color: var(--color-danger);
  }

  .day[aria-current="date"] {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }

  .day[data-busy]::after {
    position: absolute;
    inset-block-end: 2px;
    inset-inline-start: calc(50% - 2px);
    inline-size: 4px;
    block-size: 4px;
    border-radius: 50%;
    background: currentcolor;
    content: "";
    opacity: 0.7;
  }

  .blank {
    cursor: default;
  }
</style>
