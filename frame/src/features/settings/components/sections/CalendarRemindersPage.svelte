<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Button from "$shared/ui/Button";
  import * as state from "../../lib/settings-state.svelte";
</script>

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
<SettingsGroup title={m.calendar_settings_invitations()}
  ><PreferenceSelect
    id="calendar.invitation_decline"
    preference="calendar.invitation_decline"
  /><PreferenceSelect
    id="calendar.invitation_cancel"
    preference="calendar.invitation_cancel"
  /></SettingsGroup
>
