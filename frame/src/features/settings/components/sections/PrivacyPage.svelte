<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { IS_WINDOWS } from "$shared/platform";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import { showPreviews } from "../../lib/settings-model";
  import ClearBrowsingData from "../ClearBrowsingData.svelte";
  import ClearOnQuit from "../ClearOnQuit.svelte";
  import PreviewToggle from "../PreviewToggle.svelte";
  import ProtectionControls from "../ProtectionControls.svelte";
  import VpnGroup from "../VpnGroup.svelte";
  import WindowsPrivacy from "../WindowsPrivacy.svelte";
</script>

<ProtectionControls />
{#if IS_WINDOWS}<WindowsPrivacy />{/if}
<VpnGroup />
<SettingsGroup title={m.settings_browsing_data()}>
  {#if showPreviews}<PreviewToggle id="privacy.cleanup" />{/if}
  <ClearBrowsingData />
  <ClearOnQuit />
</SettingsGroup>
