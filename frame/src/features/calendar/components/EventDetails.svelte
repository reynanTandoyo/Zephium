<!--
  What one event is: when, where, who, and the actions its calendar allows.
  Read-only calendars and recurring series show no edit control; the reason is
  said instead. Deleting asks first, and says when it deletes a whole series.
-->
<script lang="ts">
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import IconButton from "$shared/ui/IconButton";
  import { editPolicy, meetingLink, type PlacedEvent } from "$domain/calendar";
  import type { CalendarFault } from "$domain/calendar";
  import {
    eventWhen,
    faultText,
    kindText,
    reminderLabel,
    rsvpText,
    safeColor,
  } from "../lib/format";
  import { placeLink } from "../lib/place";

  let {
    event,
    calendarName,
    pending,
    fault,
    onedit,
    ondelete,
    onjoin,
    task,
    ontask,
    onduplicate,
    onclose,
    confirming = $bindable(false),
  }: {
    event: PlacedEvent;
    calendarName: string;
    /** A native call for this event is in flight. */
    pending: boolean;
    fault: CalendarFault | null;
    onedit: () => void;
    ondelete: () => void;
    onjoin: (url: string) => void;
    /** Where a task made from this event stands. */
    task: "idle" | "pending" | "done" | "exists" | "failed";
    ontask: () => void;
    /** Opens a new event with this one's fields; absent with no writable calendar. */
    onduplicate?: () => void;
    onclose: () => void;
    /** Delete is waiting for its yes (also asked by the Backspace key, T-730). */
    confirming?: boolean;
  } = $props();

  const occurrence = $derived(event.occurrence);
  const policy = $derived(editPolicy(occurrence));
  const meeting = $derived(meetingLink(occurrence));
  const place = $derived(placeLink(occurrence.location));

  function openPlace(url: string) {
    if (window.getSelection()?.toString()) return;
    onjoin(url);
  }
  const calendarLine = $derived(
    occurrence.recurring ? `${calendarName} · ${m.calendar_repeats()}` : calendarName,
  );
  // Google names the calendar itself as organizer of an event on a shared or
  // resource calendar; that is no person to ask, so the line is left out.
  const organizer = $derived(
    /@(group|resource)\.calendar\.google\.com$/iu.test(occurrence.organizer?.email ?? "")
      ? null
      : occurrence.organizer,
  );
  // Anything for the second card: where, notes, reminders and who.
  const facts = $derived(
    occurrence.location !== "" ||
      occurrence.description !== "" ||
      occurrence.reminders.length > 0 ||
      organizer !== null ||
      occurrence.attendees.length > 0,
  );
  // Another event was picked: the question was about the last one.
  $effect(() => {
    void event.id;
    confirming = false;
  });
</script>

<section class="details" aria-label={occurrence.summary || m.calendar_untitled()}>
  <header>
    <span class="swatch" style:--event-color={safeColor(occurrence.color)} aria-hidden="true"
    ></span>
    <h2>{occurrence.summary || m.calendar_untitled()}</h2>
    <IconButton
      icon={Cancel01Icon}
      label={m.calendar_close()}
      size={14}
      buttonSize={28}
      onclick={onclose}
    />
  </header>
  <!-- When and where it is, in a card like the editor's. -->
  <div class="group">
    {#if kindText(occurrence.kind)}
      <p class="kind">{kindText(occurrence.kind)}</p>
    {/if}
    <p class="when">{eventWhen(event)}</p>
    <p class="calendar">{calendarLine}</p>
    {#if meeting}
      <div class="join">
        <Button variant="primary" onclick={() => onjoin(meeting.url)}>
          {m.calendar_join()}
        </Button>
      </div>
    {/if}
  </div>

  {#if facts}
    <dl class="group">
      {#if occurrence.location}
        <div>
          <dt>{m.calendar_field_location()}</dt>
          <dd>
            {#if place}
              <button
                type="button"
                class="place-link"
                title={place.kind === "link"
                  ? m.calendar_open_place_link()
                  : m.calendar_open_in_maps()}
                onclick={() => openPlace(place.url)}>{occurrence.location}</button
              >
            {:else}
              {occurrence.location}
            {/if}
          </dd>
        </div>
      {/if}
      {#if occurrence.description}
        <div>
          <dt>{m.calendar_field_notes()}</dt>
          <dd class="notes">{occurrence.description}</dd>
        </div>
      {/if}
      {#if occurrence.reminders.length > 0}
        <div>
          <dt>{m.calendar_field_reminder()}</dt>
          <dd>{occurrence.reminders.map(reminderLabel).join(", ")}</dd>
        </div>
      {/if}
      {#if organizer}
        <div>
          <dt>{m.calendar_organizer()}</dt>
          <dd>{organizer.name || organizer.email}</dd>
        </div>
      {/if}
      {#if occurrence.attendees.length > 0}
        <div>
          <dt>{m.calendar_attendees()}</dt>
          <dd>
            <ul>
              {#each occurrence.attendees as person (person.email)}
                <li>
                  {person.name || person.email}
                  <span class="reply">{rsvpText(person.partstat)}</span>
                </li>
              {/each}
            </ul>
          </dd>
        </div>
      {/if}
    </dl>
  {/if}

  <div class="task">
    <Button
      variant="ghost"
      size="compact"
      pending={task === "pending"}
      disabled={task === "done" || task === "exists"}
      onclick={ontask}>{m.calendar_create_task()}</Button
    >
    <span class="task-state" role="status"
      >{task === "done"
        ? m.calendar_task_created()
        : task === "exists"
          ? m.calendar_task_exists()
          : task === "failed"
            ? m.calendar_task_failed()
            : ""}</span
    >
  </div>

  {#if policy === "read-only"}
    <p class="note">{m.calendar_read_only_note()}</p>
  {/if}

  {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}

  {#if policy === "edit"}
    {#if confirming}
      <p class="note" role="alert">{m.calendar_delete_confirm()}</p>
      <div class="actions">
        <Button variant="danger" {pending} onclick={ondelete}>{m.calendar_delete()}</Button>
        <Button disabled={pending} onclick={() => (confirming = false)}
          >{m.calendar_cancel()}</Button
        >
      </div>
    {:else}
      <div class="actions">
        <Button onclick={onedit}>{m.calendar_edit()}</Button>
        {#if onduplicate}<Button variant="ghost" onclick={onduplicate}
            >{m.calendar_duplicate()}</Button
          >{/if}
        <!-- A repeating event asks which events instead of confirming here. -->
        <Button
          variant="ghost"
          onclick={() => (occurrence.recurring ? ondelete() : (confirming = true))}
          >{m.calendar_delete()}</Button
        >
      </div>
    {/if}
  {:else if onduplicate}
    <div class="actions">
      <Button onclick={onduplicate}>{m.calendar_duplicate()}</Button>
    </div>
  {/if}
</section>

<style>
  /* The same frame as the editor (EventEditor): 16px from the panel's edges,
     a title row as wide as the cards, and the cards' own corner, fill and
     edge, so details and editor read as one panel. */
  .details {
    display: grid;
    align-content: start;
    gap: 10px;
    padding: 16px;
    color: var(--color-text);
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-block-size: 28px;
  }

  .group {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
    background: var(--color-fill);
  }

  .reply {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .reply::before {
    content: " · ";
  }

  .kind {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  h2 {
    flex: 1;
    min-inline-size: 0;
    margin: 0;
    font-size: var(--text-title);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .swatch {
    flex: none;
    inline-size: 10px;
    block-size: 10px;
    border-radius: var(--radius-capsule);
    background: var(--event-color);
  }

  p {
    margin: 0;
  }

  .when {
    font-size: var(--text-body);
  }

  .calendar,
  .note {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .join {
    display: flex;
  }

  /* Each fact is a field label over its value, as in the editor. */
  dl > div {
    display: grid;
    gap: 2px;
    min-inline-size: 0;
  }

  dt {
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
  }

  dd {
    margin: 0;
    font-size: var(--text-body);
    overflow-wrap: anywhere;
  }

  .place-link {
    display: inline;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: none;
    color: inherit;
    font: inherit;
    line-height: inherit;
    letter-spacing: inherit;
    text-align: start;
    overflow-wrap: anywhere;
    cursor: pointer;
    user-select: text;
    appearance: none;
  }

  .place-link:hover {
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .place-link:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }

  .notes {
    white-space: pre-wrap;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .task {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .task-state {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .error {
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
