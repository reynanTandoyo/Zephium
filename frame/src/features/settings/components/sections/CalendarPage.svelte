<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadCalendarSettings } from "$features/calendar";
  import LazyView from "$shared/ui/LazyView";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";
  import MeetingRoomRow from "../MeetingRoomRow.svelte";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Button from "$shared/ui/Button";
  import Chip from "$shared/ui/Chip";
  import Select from "$shared/ui/Select";
  import { preferences } from "$domain/preferences";
  import { getLocale } from "$shared/i18n/runtime";
  import { fields } from "../../lib/catalog";
  import * as state from "../../lib/settings-state.svelte";

  /** The seven days as ISO weekdays, 1 Monday to 7 Sunday, as the setting stores them. */
  const WEEKDAYS = [1, 2, 3, 4, 5, 6, 7];
  /** June 7, 2026 is a Sunday, so day 1 is June 8. */
  const dayName = (day: number) =>
    new Intl.DateTimeFormat(getLocale(), { weekday: "short" }).format(new Date(2026, 5, 7 + day));

  /** The working days shown as on. A stored list that is not valid shows Monday to Friday,
   *  the same fallback the grid uses. */
  let workDays = $derived.by(() => {
    const days = preferences
      .value("calendar.work_days")
      .split(",")
      .filter((day) => /^[1-7]$/.test(day));
    const valid = days.length > 0 && days.every((day, i) => days.indexOf(day) === i);
    return valid ? days : ["1", "2", "3", "4", "5"];
  });

  /** The end times offered: only those later than the start. */
  let workStart = $derived(preferences.value("calendar.work_start"));
  let endOptions = $derived(
    fields["calendar.work_end"].options
      .filter((option) => option.value > workStart)
      .map((option) => ({ value: option.value, label: option.label() })),
  );

  /** Turns a day on or off and saves the sorted list. The last working day stays on. */
  function toggleDay(day: number) {
    const key = String(day);
    const on = workDays.includes(key);
    if (on && workDays.length === 1) return;
    const next = on ? workDays.filter((item) => item !== key) : [...workDays, key];
    void preferences.set("calendar.work_days", next.sort().join(","));
  }
</script>

<SettingsGroup
  title={m.calendar_accounts_title()}
  description={m.calendar_settings_timezone_note()}
>
  <div class="body">
    <LazyView
      loader={loadCalendarSettings}
      loadingLabel={m.surface_loading()}
      failureLabel={m.surface_render_failed()}
      retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
    >
  </div>
</SettingsGroup>
<SettingsGroup title={m.calendar_time_zone_title()}
  ><PreferenceSelect id="calendar.time_zone" preference="calendar.time_zone" /><PreferenceSelect
    id="calendar.secondary_time_zone"
    preference="calendar.secondary_time_zone"
  /></SettingsGroup
>
<SettingsGroup
  title={m.calendar_working_hours_title()}
  description={m.calendar_working_hours_help()}
  ><SettingsRow settingId="calendar.work_days" title={fields["calendar.work_days"].label()}
    ><div class="days" role="group" aria-label={fields["calendar.work_days"].label()}>
      {#each WEEKDAYS as day (day)}
        <Chip
          label={dayName(day)}
          selected={workDays.includes(String(day))}
          disabled={preferences.saving() ||
            (workDays.includes(String(day)) && workDays.length === 1)}
          onclick={() => toggleDay(day)}
        />
      {/each}
    </div></SettingsRow
  ><PreferenceSelect id="calendar.work_start" preference="calendar.work_start" /><PreferenceSwitch
    id="calendar.quick_create"
    preference="calendar.quick_create"
  /><PreferenceSelect id="calendar.custom_days" preference="calendar.custom_days" /><SettingsRow
    settingId="calendar.work_end"
    title={fields["calendar.work_end"].label()}
    description={fields["calendar.work_end"].description()}
    ><Select
      label={fields["calendar.work_end"].label()}
      labelHidden
      value={preferences.value("calendar.work_end")}
      disabled={preferences.saving()}
      options={endOptions}
      onchange={(value) => void preferences.set("calendar.work_end", value)}
    /></SettingsRow
  ><SettingsRow title={m.calendar_work_week_start_link()}
    ><Button variant="ghost" size="compact" onclick={() => state.select("general")}
      >{m.section_general()}</Button
    ></SettingsRow
  ></SettingsGroup
>
<SettingsGroup title={m.calendar_reminders_title()}
  ><PreferenceSwitch id="calendar.reminders" preference="calendar.reminders" /><PreferenceSelect
    id="calendar.default_reminder"
    preference="calendar.default_reminder"
  /><SettingsRow title={m.notifications_manage_link()}
    ><Button variant="ghost" size="compact" onclick={() => state.select("notifications")}
      >{m.section_notifications()}</Button
    ></SettingsRow
  ></SettingsGroup
>
<SettingsGroup title={m.calendar_teams_join_title()}
  ><PreferenceSelect
    id="calendar.teams_join_target"
    preference="calendar.teams_join_target"
  /><MeetingRoomRow /></SettingsGroup
>
<SettingsGroup title={m.calendar_settings_invitations()}
  ><PreferenceSelect
    id="calendar.invitation_decline"
    preference="calendar.invitation_decline"
  /><PreferenceSelect
    id="calendar.invitation_cancel"
    preference="calendar.invitation_cancel"
  /></SettingsGroup
>

<style>
  .body {
    padding: 14px 16px;
  }

  .days {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }
</style>
