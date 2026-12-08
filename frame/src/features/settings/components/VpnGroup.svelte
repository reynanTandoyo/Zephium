<script lang="ts">
  import { commands } from "$shared/ipc/bindings";
  import { IS_MAC } from "$shared/platform";
  import { VPN_EXTENSIONS, isVpnExtension, vpnExtensionListing } from "$domain/extensions";
  import { surface } from "$domain/surface";
  import { webext } from "$domain/webext";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import * as m from "$shared/i18n/messages";
  import PasswordManagerCard from "./PasswordManagerCard.svelte";
  import PasswordManagerPicker from "./PasswordManagerPicker.svelte";

  let installed = $derived(webext.list().filter((extension) => isVpnExtension(extension.id)));
  let offered = $derived(
    VPN_EXTENSIONS.filter((vpn) => !installed.some((extension) => extension.id === vpn.id)),
  );
  let anyEnabled = $derived(installed.some((extension) => extension.enabled));

  const canPin = (extension: { pinned: boolean }) =>
    extension.pinned || webext.pinnedCount() < webext.MAX_PINNED;

  function pinReason(name: string): string {
    const full = m.settings_vpn_pin_desc({ name, max: webext.MAX_PINNED });
    const parts = full.split(/(?<=[.。！？!?])\s+/u).filter(Boolean);
    return parts.length > 1 ? parts[parts.length - 1]! : full;
  }

  function toggleAll(next: boolean) {
    for (const extension of installed) {
      if (extension.enabled !== next) {
        void webext.setEnabled(extension.id, next);
      }
    }
  }

  function add(id: string) {
    if (!isVpnExtension(id)) return;
    void commands.browserOpenUrl(vpnExtensionListing(id), true);
    void surface.close();
  }
</script>

<SettingsGroup
  title={m.settings_vpn_title()}
  description={IS_MAC ? m.settings_vpn_mac_note() : undefined}
>
  <SettingsRow
    settingId="vpn-master"
    title={m.settings_vpn_title()}
    description={m.settings_vpn_use_desc()}
  >
    <Switch
      label={m.settings_vpn_title()}
      labelHidden
      checked={anyEnabled}
      disabled={installed.length === 0}
      onchange={toggleAll}
    />
  </SettingsRow>

  <div class="pm-body">
    {#if installed.length === 0}
      <p class="pm-empty">{m.settings_vpn_none_installed()}</p>
    {/if}

    <div class="pm-grid" role="list">
      {#each installed as extension (extension.id)}
        <div class="pm-item" role="listitem">
          <PasswordManagerCard
            view={extension}
            name={extension.name}
            canPin={canPin(extension)}
            pinReason={pinReason(extension.name)}
            onuse={(enabled) => void webext.setEnabled(extension.id, enabled)}
            onpin={(pinned) => void webext.setPinned(extension.id, pinned)}
            onremove={() => void webext.uninstall(extension.id)}
            onoptions={extension.has_options && extension.enabled
              ? () => void webext.openOptions(extension.id)
              : undefined}
          />
        </div>
      {/each}
      {#if !IS_MAC}
        <div class="pm-item" role="listitem">
          <PasswordManagerPicker {offered} addLabel={m.settings_vpn_add()} onpick={add} />
        </div>
      {/if}
    </div>
  </div>
</SettingsGroup>

<style>
  .pm-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 16px 14px;
  }

  .pm-empty {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-caption);
    line-height: 1.45;
  }

  .pm-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, 168px);
    gap: 12px;
  }

  .pm-item {
    display: flex;
  }
</style>
