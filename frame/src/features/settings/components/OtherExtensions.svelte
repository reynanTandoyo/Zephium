<!--
  The extensions that are neither a password manager nor a VPN (T-1252): each
  with its icon, name and switch, and the way to the extension manager for the
  rest. The other two kinds have their own cards above.
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { isPasswordManager, isVpnExtension } from "$domain/extensions";
  import { surface as browserPage } from "$domain/surface";
  import { webext } from "$domain/webext";
  import Button from "$shared/ui/Button";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";

  let others = $derived(
    webext
      .list()
      .filter((extension) => !isPasswordManager(extension.id) && !isVpnExtension(extension.id)),
  );
</script>

<SettingsGroup title={m.section_extensions()}>
  {#each others as extension (extension.id)}
    <SettingsRow title={extension.name}>
      <span class="use">
        {#if extension.icon}<img src={extension.icon} alt="" />{/if}
        <Switch
          label={m.settings_passwords_use({ name: extension.name })}
          labelHidden
          checked={extension.enabled}
          onchange={(next) => void webext.setEnabled(extension.id, next)}
        />
      </span>
    </SettingsRow>
  {/each}
  <SettingsRow title={m.webext_manage()} description={m.section_extensions_description()}>
    <Button size="compact" onclick={() => void browserPage.open("extensions")}
      >{m.webext_manage()}</Button
    >
  </SettingsRow>
</SettingsGroup>

<style>
  .use {
    display: inline-flex;
    align-items: center;
    gap: 12px;
  }

  img {
    inline-size: 24px;
    block-size: 24px;
    object-fit: contain;
  }
</style>
