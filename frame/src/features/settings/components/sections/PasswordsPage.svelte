<!--
  Settings > Passwords and extensions (T-1217): the password manager and which
  one a website uses, passkeys, and the way to the extension manager.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { surface as browserPage } from "$domain/surface";
  import { webext } from "$domain/webext";
  import Button from "$shared/ui/Button";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import PasskeysGroup from "../PasskeysGroup.svelte";
  import PasswordManagerGroup from "../PasswordManagerGroup.svelte";
  import PasswordManagerSites from "../PasswordManagerSites.svelte";

  onMount(() => void webext.refresh());
  /** The names of the extensions that are switched on. */
  const names = $derived(
    webext
      .list()
      .filter((extension) => extension.enabled)
      .map((extension) => extension.name)
      .join(", "),
  );
</script>

<PasswordManagerGroup />
<PasswordManagerSites />
<PasskeysGroup />
<SettingsGroup title={m.section_extensions()}>
  <SettingsRow
    title={m.section_extensions()}
    description={names || m.section_extensions_description()}
  >
    <Button size="compact" onclick={() => void browserPage.open("extensions")}
      >{m.webext_manage()}</Button
    >
  </SettingsRow>
</SettingsGroup>
