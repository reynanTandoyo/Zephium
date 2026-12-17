<script lang="ts">
  import { preferences, type PreferenceKey } from "$domain/preferences";
  import { fields, type FieldId } from "../lib/catalog";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Select from "$shared/ui/Select";

  /** `id` names the row (labels, options, search); `preference` is what it
   *  changes. The catalog's option values are the preference's own values.
   *  `placement` is passed to the select: `below` keeps its list off its button. */
  let {
    id,
    preference,
    placement = "over",
  }: { id: FieldId; preference: PreferenceKey; placement?: "over" | "below" } = $props();
  const uid = $props.id();
  let field = $derived(fields[id]);
  let choices = $derived<
    ReadonlyArray<{ value: string; label: () => string; description?: () => string }>
  >("options" in field ? field.options : []);
  let options = $derived(choices.map((option) => ({ value: option.value, label: option.label() })));
  let value = $derived(preferences.value(preference));
  // A field whose choices describe themselves (T-800) shows the picked
  // choice's text in place of its one summary; search keeps the summary.
  let details = $derived(
    choices.flatMap((option) =>
      option.description ? [{ value: option.value, text: option.description() }] : [],
    ),
  );
  // Native applies its default for a value it does not know; so does the text.
  let shown = $derived(
    details.some((detail) => detail.value === value) ? value : String(field.initial),
  );
  const detailId = (choice: string) => `${uid}-detail-${choice}`;
</script>

<!-- Every choice's text sits in one grid cell, so the row is as tall as the
     longest in this language and width whichever is picked: switching moves
     nothing (DEC-022). Only the picked one is visible and read out. -->
{#snippet choiceDetail()}
  <span class="choice-detail">
    {#each details as detail (detail.value)}
      <span
        id={detailId(detail.value)}
        class="choice"
        class:choice-off={detail.value !== shown}
        aria-hidden={detail.value !== shown ? "true" : undefined}
        data-choice={detail.value}>{detail.text}</span
      >
    {/each}
  </span>
{/snippet}

<SettingsRow
  settingId={id}
  title={field.label()}
  description={field.description()}
  descriptionContent={details.length > 0 ? choiceDetail : undefined}
  ><Select
    label={field.label()}
    labelHidden
    {value}
    disabled={preferences.saving()}
    {options}
    {placement}
    describedby={details.length > 0 ? detailId(shown) : undefined}
    steady={details.length > 0}
    onchange={(next) => void preferences.set(preference, next)}
  /></SettingsRow
>

<style>
  .choice-detail {
    display: grid;
    align-items: start;
  }

  .choice {
    grid-area: 1 / 1;
  }

  /* Not 'hidden': the global utility of that name removes the element, and
     the select would lose the width of its widest choice. */
  .choice-off {
    visibility: hidden;
  }
</style>
