<!--
  Quick add (T-719): a small card beside the slot that was clicked. The title
  may carry its time ("Lunch tomorrow 1pm"); the line under it says what was
  read, and the grid's placeholder follows it. Save writes the event, More
  options carries it into the full editor.
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import {
    parseQuick,
    type CalendarFault,
    type QuickResult,
    type QuickSlot,
  } from "$domain/calendar";
  import { isComposing } from "$shared/lib/keyboard";
  import { eventWhen, faultText } from "../lib/format";

  let {
    from,
    calendarName,
    place,
    pending,
    fault,
    height = $bindable(0),
    onchange,
    onsave,
    onmore,
    oncancel,
  }: {
    /** The slot that was clicked; what the text does not say comes from it. */
    from: QuickSlot;
    /** The calendar the event goes to. */
    calendarName: string;
    /** Where the card sits in the view, in pixels from its top start corner. */
    place: { top: number; left: number };
    pending: boolean;
    fault: CalendarFault | null;
    /** The card's own height, so the page can keep it inside the view. */
    height?: number;
    /** The text was read again: the placeholder follows it. */
    onchange: (result: QuickResult) => void;
    onsave: (result: QuickResult) => void;
    onmore: (result: QuickResult) => void;
    oncancel: () => void;
  } = $props();

  let text = $state("");
  const result = $derived(parseQuick(text, from));

  $effect(() => {
    onchange(result);
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (pending) return;
    onsave(result);
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape" && !isComposing(event)) {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    }
  }

  /** Focuses the title once the card is placed. */
  function focusFirst(node: HTMLElement) {
    node.querySelector<HTMLInputElement>("input")?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form
  class="quick"
  aria-label={m.calendar_quick_title()}
  style:inset-block-start="{place.top}px"
  style:inset-inline-start="{place.left}px"
  bind:offsetHeight={height}
  onsubmit={submit}
  onkeydown={keydown}
  use:focusFirst
>
  <Field
    label={m.calendar_field_title()}
    bind:value={text}
    placeholder={m.calendar_quick_placeholder()}
    autocomplete="off"
    maxlength={1000}
  />
  <p class="when">{eventWhen(result)}</p>
  <p class="where">{m.calendar_quick_in({ calendar: calendarName })}</p>
  {#if fault}<p class="fault" role="alert">{faultText(fault)}</p>{/if}
  <div class="actions">
    <Button variant="ghost" size="compact" onclick={oncancel}>{m.action_cancel()}</Button>
    <Button variant="ghost" size="compact" onclick={() => onmore(result)}
      >{m.calendar_quick_more()}</Button
    >
    <Button variant="primary" size="compact" type="submit" disabled={pending}
      >{m.calendar_save()}</Button
    >
  </div>
</form>

<style>
  .quick {
    position: absolute;
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 6px;
    box-sizing: border-box;
    inline-size: 300px;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
  }

  .when,
  .where,
  .fault {
    margin: 0;
    font-size: var(--text-label);
  }

  .when {
    color: var(--color-text);
  }

  .where {
    color: var(--color-muted);
  }

  .fault {
    color: var(--color-danger);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-block-start: 4px;
  }
</style>
