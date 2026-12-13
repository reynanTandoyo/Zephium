<!--
  A calendar's own name and colour (T-727), in the side panel. Nothing is
  saved while the colour is dragged: Save writes once. Use original goes back
  to the name and colour the account gives the calendar.
-->
<script lang="ts">
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import SwatchPicker from "$shared/ui/SwatchPicker";
  import Field from "$shared/ui/Field";
  import IconButton from "$shared/ui/IconButton";
  import { calendar, type CalendarFault } from "$domain/calendar";
  import { colours } from "$domain/colours";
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
  // Import and export (T-728): the outcome of the last one, in words.
  let filing = $state<"import" | "export" | null>(null);
  let filed = $state<string | null>(null);
  let fileFault = $state<CalendarFault | null>(null);

  async function importFile() {
    filing = "import";
    filed = null;
    fileFault = null;
    const result = await calendar.importFile(entry.id);
    filing = null;
    if (!result.ok) fileFault = result.error;
    else if (result.value)
      filed = m.calendar_imported({ added: result.value.added, skipped: result.value.skipped });
  }

  async function exportFile() {
    filing = "export";
    filed = null;
    fileFault = null;
    const result = await calendar.exportFile(entry.id, entry.name);
    filing = null;
    if (!result.ok) fileFault = result.error;
    else if (result.value) filed = m.calendar_exported();
  }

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
    <SwatchPicker
      label={m.calendar_look_colour()}
      colours={colours.all()}
      value={color}
      onpick={(next) => (color = next)}
      onadd={(hex, name) => colours.addCustom(hex, name)}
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
  <section class="file" aria-label={m.calendar_file_title()}>
    <h3>{m.calendar_file_title()}</h3>
    {#if !entry.read_only}
      <Button
        pending={filing === "import"}
        disabled={filing !== null}
        onclick={() => void importFile()}>{m.calendar_import_ics()}</Button
      >
    {/if}
    <Button
      pending={filing === "export"}
      disabled={filing !== null}
      onclick={() => void exportFile()}>{m.calendar_export_ics()}</Button
    >
    {#if filed}<p class="note" role="status">{filed}</p>{/if}
    {#if fileFault}<p class="error" role="alert">{faultText(fileFault)}</p>{/if}
  </section>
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

  .file {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: 8px;
    padding-block-start: 12px;
    border-block-start: 1px solid var(--color-border);
  }

  h3 {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 600;
  }

  .note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }
</style>
