<!--
  Settings > Websites (T-1216): what each website may do and what it stored
  here. The defaults for all websites are the page's other tab, Permissions.
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import { showPreviews } from "../../lib/settings-model";
  import PreviewNotice from "../PreviewNotice.svelte";
  import PreviewSelect from "../PreviewSelect.svelte";
  import SiteData from "../SiteData.svelte";
  import SiteExceptions from "../SiteExceptions.svelte";
  import SiteSettings from "../SiteSettings.svelte";
</script>

<SettingsGroup title={m.site_settings_title()} description={m.site_settings_help()}>
  <SiteSettings />
</SettingsGroup>
<SettingsGroup title={m.settings_browsing_data()}>
  <SiteData />
</SettingsGroup>
{#if showPreviews}
  <PreviewNotice />
  <SettingsGroup title={m.settings_site_permissions()}
    ><PreviewSelect id="privacy.camera" /><PreviewSelect id="privacy.microphone" /><PreviewSelect
      id="privacy.location"
    /><PreviewSelect id="privacy.notifications" /></SettingsGroup
  >
  <SettingsGroup title={m.privacy_media_group()}
    ><PreviewSelect id="privacy.popups" /><PreviewSelect id="privacy.clipboard" /><PreviewSelect
      id="privacy.automatic-downloads"
    /><PreviewSelect id="privacy.sound" /></SettingsGroup
  >
  <SiteExceptions />
{/if}
