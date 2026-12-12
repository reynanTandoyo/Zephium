<!--
  Guests of an event (T-718): the list with each reply, a remove button per
  guest and a field to add one. The calendar account sends the invitations
  when the event is saved.
-->
<script lang="ts">
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import type { CalendarPersonV1 } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import IconButton from "$shared/ui/IconButton";
  import { isComposing } from "$shared/lib/keyboard";
  import { isGuestAddress, rsvpText } from "../lib/format";

  let {
    guests = $bindable([]),
    people,
  }: {
    /** The addresses invited, as the draft will send them. */
    guests?: string[];
    /** The guests as the server knows them, with their replies. */
    people: readonly CalendarPersonV1[];
  } = $props();

  const uid = $props.id();
  let entry = $state("");
  let invalid = $state(false);

  const known = (email: string) =>
    people.find((person) => person.email.toLowerCase() === email.toLowerCase());

  function add() {
    const typed = entry
      .split(/[\s,;]+/u)
      .map((part) => part.trim().replace(/^mailto:/iu, ""))
      .filter((part) => part !== "");
    if (typed.length === 0) return;
    if (!typed.every(isGuestAddress)) {
      invalid = true;
      return;
    }
    const next = [...guests];
    for (const email of typed) {
      if (!next.some((item) => item.toLowerCase() === email.toLowerCase())) next.push(email);
    }
    guests = next.slice(0, 100);
    entry = "";
    invalid = false;
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !isComposing(event)) {
      // Enter adds the guest instead of saving the event.
      event.preventDefault();
      add();
    }
  }
</script>

<!-- One label for the whole block; the field and its Add button share one row,
     and the guests already added are listed under it. -->
<div class="guests" role="group" aria-labelledby={`${uid}-label`}>
  <span class="label" id={`${uid}-label`}>{m.calendar_guests()}</span>
  <div class="add">
    <Field
      label={m.calendar_guests()}
      labelHidden
      type="email"
      bind:value={entry}
      autocomplete="off"
      maxlength={2000}
      error={invalid ? m.calendar_guest_invalid() : undefined}
      onkeydown={keydown}
      oninput={() => (invalid = false)}
    />
    <Button disabled={entry.trim() === ""} onclick={add}>{m.calendar_guest_add()}</Button>
  </div>
  {#if guests.length > 0}
    <ul>
      {#each guests as email (email)}
        {@const person = known(email)}
        <li>
          <span class="who">
            <span class="name">{person?.name || email}</span>
            {#if person}<span class="reply" data-reply={person.partstat}
                >{rsvpText(person.partstat)}</span
              >{/if}
          </span>
          <IconButton
            icon={Cancel01Icon}
            label={m.calendar_guest_remove({ email })}
            size={14}
            buttonSize={28}
            onclick={() => (guests = guests.filter((item) => item !== email))}
          />
        </li>
      {/each}
    </ul>
    <p class="hint">{m.calendar_guests_hint()}</p>
  {/if}
</div>

<style>
  .guests {
    display: grid;
    gap: 6px;
    min-inline-size: 0;
  }

  /* The same label as every field in the editor (shared/ui Field). */
  .label {
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
  }

  /* The field and its button are the one control height, so their tops line
     up; an error under the field grows the row downwards only. */
  .add {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
    gap: 8px;
  }

  ul {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-inline-size: 0;
  }

  .who {
    display: flex;
    flex-direction: column;
    min-inline-size: 0;
  }

  .name {
    overflow: hidden;
    font-size: var(--text-label);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .reply {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .hint {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }
</style>
