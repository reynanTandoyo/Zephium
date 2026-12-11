<!--
  A calendar's own name and colour (T-727), in the side panel. Nothing is
  saved while the colour is dragged: Save writes once. Use original goes back
  to the name and colour the account gives the calendar.
-->
<script lang="ts">
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import ColorWell from "$shared/ui/ColorWell";
  import Field from "$shared/ui/Field";
  import IconButton from "$shared/ui/IconButton";
  import { calendar, type CalendarFault } from "$domain/calendar";
  import type { CalendarV1 } from "$shared/ipc/bindings";
  import { faultText } from "../lib/format";

  const MAX_NAME = 100;
  const FALLBACK_COLOR = "#3366ff";

  let { entry, onclose }: { entry: CalendarV1; onclose: () => void } = $props();

  const hex = (value: string | null) =>
    value && /^#[0-9a-f]{6}$/iu.test(value) ? value.toLowerCase() : FALLBACK_COLOR;
  // svelte-ignore state_referenced_locally
  let name = $state(entry.name);
  // svelte-ignore state_referenced_locally
  let color = $state(hex(entry.color));
  let saving = $state(false);
  let fault = $state<CalendarFault | null>(null);

  async function save(next: { name: string | null; color: string | null }) {
    saving = true;
    fault = null;
    const result = await calendar.setDisplay(entry.id, next.name, next.color);
    saving = false;
    if (result.ok) onclose();
    else fault = result.error;
  }
</script>

<section class="look" aria-label={m.calendar_look_title({ name: entry.name })}>
  <header>
    <h2>{m.calendar_look_title({ name: entry.name })}</h2>
    <IconButton icon={Cancel01Icon} label={m.calendar_close()} onclick={onclose} />
  </header>
  <Field label={m.calendar_look_name()} bind:value={name} maxlength={MAX_NAME} />
  <div class="colour">
    <span class="colour-label">{m.calendar_look_colour()}</span>
    <ColorWell
      label={m.calendar_look_colour()}
      hexLabel={m.calendar_look_colour_hex()}
      invalidLabel={m.calendar_look_colour_invalid()}
      value={color}
      onchange={(next) => (color = next)}
    />
  </div>
  {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}
  <div class="actions">
    <Button
      variant="primary"
      pending={saving}
      disabled={saving || !name.trim()}
      onclick={() => void save({ name: name.trim(), color })}>{m.calendar_look_save()}</Button
    >
    <Button variant="ghost" disabled={saving} onclick={() => void save({ name: null, color: null })}
      >{m.calendar_look_reset()}</Button
    >
  </div>
</section>

<style>
  .look {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 16px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  h2 {
    margin: 0;
    overflow: hidden;
    font-size: var(--text-title);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .colour {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .colour-label {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }
</style>
