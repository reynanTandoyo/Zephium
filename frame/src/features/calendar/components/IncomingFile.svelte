<!--
  An .ics file opened from another program (T-1543), in the side panel. Nothing
  is written until the person picks a calendar and says yes.
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Select from "$shared/ui/Select";
  import { parseCalendarTime, type CalendarFault } from "$domain/calendar";
  import { dayHeading, faultText } from "../lib/format";

  let {
    file,
    calendars,
    initial,
    onimport,
    onclose,
  }: {
    file: { name: string; total: number; events: { title: string; date: string }[] };
    /** Calendars that take new events. */
    calendars: ReadonlyArray<{ id: string; name: string }>;
    initial: string;
    onimport: (id: string) => Promise<CalendarFault | null>;
    onclose: () => void;
  } = $props();

  let picked = $state("");
  // The default calendar may be one that takes no new events.
  const target = $derived(
    picked ||
      (calendars.some((entry) => entry.id === initial) ? initial : (calendars[0]?.id ?? "")),
  );
  let saving = $state(false);
  let fault = $state<CalendarFault | null>(null);

  const dateText = (text: string) => {
    const date = parseCalendarTime(text);
    return date ? dayHeading(date) : text;
  };

  async function add() {
    saving = true;
    fault = null;
    fault = await onimport(target);
    saving = false;
  }
</script>

<section class="incoming" aria-label={m.calendar_incoming_title({ name: file.name })}>
  <h2>{m.calendar_incoming_title({ name: file.name })}</h2>
  <p class="note">{m.calendar_incoming_count({ count: file.total })}</p>
  <ul>
    {#each file.events as event, index (index)}
      <li>
        <span class="title">{event.title || m.calendar_untitled()}</span>
        <span class="note">{dateText(event.date)}</span>
      </li>
    {/each}
  </ul>
  {#if file.total > file.events.length}
    <p class="note">{m.calendar_incoming_more({ count: file.total - file.events.length })}</p>
  {/if}
  {#if calendars.length > 0}
    <Select
      label={m.calendar_incoming_calendar()}
      options={calendars.map((entry) => ({ value: entry.id, label: entry.name }))}
      value={target}
      disabled={saving}
      onchange={(next) => (picked = next)}
    />
  {:else}
    <p class="note">{m.calendar_incoming_no_calendar()}</p>
  {/if}
  {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}
  <div class="actions">
    {#if calendars.length > 0}
      <Button
        variant="primary"
        pending={saving}
        disabled={saving || !target}
        onclick={() => void add()}>{m.calendar_incoming_add()}</Button
      >
    {/if}
    <Button variant="ghost" disabled={saving} onclick={onclose}>{m.calendar_cancel()}</Button>
  </div>
</section>

<style>
  .incoming {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 16px;
  }

  h2 {
    margin: 0;
    overflow-wrap: anywhere;
    font-size: var(--text-title);
    font-weight: 600;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  p {
    margin: 0;
  }

  .note {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .error {
    color: var(--color-danger);
    font-size: var(--text-label);
  }
</style>
