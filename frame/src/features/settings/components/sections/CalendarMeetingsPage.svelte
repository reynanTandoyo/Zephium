<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import MeetingRoomRow from "../MeetingRoomRow.svelte";
</script>

<SettingsGroup title={m.calendar_teams_join_title()}
  ><PreferenceSelect
    id="calendar.teams_join_target"
    preference="calendar.teams_join_target"
  /><MeetingRoomRow /></SettingsGroup
>
