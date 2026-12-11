<!--
  The person's own video meeting room (T-729). New events can add it to their
  notes in one click; the backend admits only an https address.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import SettingsRow from "$shared/ui/SettingsRow";

  let draft = $state(untrack(() => preferences.value("calendar.meeting_url")));
  let editing = $state(false);
  let invalid = $state(false);
  let saved = $derived(preferences.value("calendar.meeting_url"));
  $effect(() => {
    const value = preferences.value("calendar.meeting_url");
    if (!editing) draft = value;
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const submitted = draft;
    await preferences.set("calendar.meeting_url", submitted.trim());
    if (draft !== submitted) return;
    invalid = preferences.saveFailed();
    if (!invalid) editing = false;
  }
</script>

<SettingsRow
  settingId="calendar.meeting_url"
  title={m.calendar_meeting_url_title()}
  description={m.calendar_meeting_url_help()}
>
  <form onsubmit={save}>
    <Field
      label={m.calendar_meeting_url_title()}
      labelHidden
      value={draft}
      autocomplete="off"
      inputmode="url"
      spellcheck={false}
      maxlength={2000}
      placeholder="https://zoom.us/j/…"
      error={invalid ? m.field_invalid_url() : undefined}
      oninput={(event) => {
        editing = true;
        invalid = false;
        draft = event.currentTarget.value;
      }}
    />
    <Button type="submit" disabled={preferences.saving() || draft.trim() === saved}>
      {m.search_save()}
    </Button>
  </form>
</SettingsRow>

<style>
  form {
    display: flex;
    align-items: start;
    gap: 8px;
    min-inline-size: 0;
  }
</style>
