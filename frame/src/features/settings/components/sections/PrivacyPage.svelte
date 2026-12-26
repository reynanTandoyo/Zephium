<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { IS_WINDOWS } from "$shared/platform";
  import Button from "$shared/ui/Button";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import { showPreviews } from "../../lib/settings-model";
  import { select } from "../../lib/settings-state.svelte";
  import ClearBrowsingData from "../ClearBrowsingData.svelte";
  import ClearOnQuit from "../ClearOnQuit.svelte";
  import PreviewToggle from "../PreviewToggle.svelte";
  import ProtectionControls from "../ProtectionControls.svelte";
  import WindowsPrivacy from "../WindowsPrivacy.svelte";
</script>

<ProtectionControls />
{#if IS_WINDOWS}<WindowsPrivacy />{/if}
<!-- The VPN's card stands with the other extensions (T-1252). -->
<SettingsGroup title={m.settings_vpn_title()}>
  <SettingsRow title={m.settings_vpn_title()} description={m.settings_vpn_use_desc()}>
    <Button size="compact" onclick={() => select("passwords", "vpn-master")}
      >{m.section_passwords()}</Button
    >
  </SettingsRow>
</SettingsGroup>
<SettingsGroup title={m.settings_browsing_data()}>
  {#if showPreviews}<PreviewToggle id="privacy.cleanup" />{/if}
  <ClearBrowsingData />
  <ClearOnQuit />
</SettingsGroup>
