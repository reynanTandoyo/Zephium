<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadCalendarSettings } from "$features/calendar";
  import LazyView from "$shared/ui/LazyView";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Button from "$shared/ui/Button";
  import * as state from "../../lib/settings-state.svelte";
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
  ><PreferenceSelect id="calendar.time_zone" preference="calendar.time_zone" /></SettingsGroup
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
  /></SettingsGroup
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
</style>
