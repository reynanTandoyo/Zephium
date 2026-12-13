<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Button from "$shared/ui/Button";
  import * as state from "../../lib/settings-state.svelte";
</script>

<SettingsGroup title={m.pref_privacy_notifications()}
  ><PreferenceSwitch id="mail.notifications" preference="mail.notifications" /><SettingsRow
    title={m.notifications_manage_link()}
    ><Button variant="ghost" size="compact" onclick={() => state.select("notifications")}
      >{m.section_notifications()}</Button
    ></SettingsRow
  ></SettingsGroup
>
<SettingsGroup title={m.mail_remote_images_title()}
  ><PreferenceSelect id="mail.remote_images" preference="mail.remote_images" /></SettingsGroup
>
<SettingsGroup title={m.mail_undo_send_title()}
  ><PreferenceSelect id="mail.undo_send" preference="mail.undo_send" /></SettingsGroup
>
