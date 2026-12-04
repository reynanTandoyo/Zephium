<script lang="ts">
  import { commands } from "$shared/ipc/bindings";
  import { IS_MAC } from "$shared/platform";
  import { VPN_EXTENSIONS, isVpnExtension, vpnExtensionListing } from "$domain/extensions";
  import { surface } from "$domain/surface";
  import { webext } from "$domain/webext";
  import Button from "$shared/ui/Button";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import * as m from "$shared/i18n/messages";

  let installed = $derived(webext.list().filter((extension) => isVpnExtension(extension.id)));
  let offered = $derived(
    VPN_EXTENSIONS.filter((vpn) => !installed.some((extension) => extension.id === vpn.id)),
  );
  let picked = $state("");
  let choice = $derived(offered.some((vpn) => vpn.id === picked) ? picked : offered[0]?.id);
  let armed = $state<string | null>(null);

  $effect(() => {
    if (armed === null) return;
    const timer = setTimeout(() => (armed = null), 3000);
    return () => clearTimeout(timer);
  });

  function remove(id: string) {
    if (armed !== id) {
      armed = id;
      return;
    }
    armed = null;
    void webext.uninstall(id);
  }

  const canPin = (extension: { pinned: boolean }) =>
    extension.pinned || webext.pinnedCount() < webext.MAX_PINNED;

  function add() {
    if (!choice || !isVpnExtension(choice)) return;
    void commands.browserOpenUrl(vpnExtensionListing(choice), true);
    void surface.close();
  }
</script>

<SettingsGroup
  title={m.settings_vpn_title()}
  description={IS_MAC ? m.settings_vpn_mac_note() : undefined}
>
  {#each installed as extension (extension.id)}
    <SettingsRow
      settingId="vpn-{extension.id}"
      title={m.settings_vpn_use({ name: extension.name })}
      description={m.settings_vpn_use_desc()}
    >
      <div class="controls">
        {#if extension.has_options && extension.enabled}
          <Button
            size="compact"
            variant="secondary"
            onclick={() => void webext.openOptions(extension.id)}>{m.webext_options()}</Button
          >
        {/if}
        <Button
          size="compact"
          variant={armed === extension.id ? "danger" : "secondary"}
          aria-label={armed === extension.id
            ? m.webext_store_remove_again({ name: extension.name })
            : undefined}
          onclick={() => remove(extension.id)}
          >{armed === extension.id ? m.action_remove() : m.webext_remove()}</Button
        >
        <Switch
          label={m.settings_vpn_use({ name: extension.name })}
          labelHidden
          checked={extension.enabled}
          onchange={(value) => void webext.setEnabled(extension.id, value)}
        />
      </div>
    </SettingsRow>
    <SettingsRow
      settingId="vpn-pin-{extension.id}"
      title={m.settings_vpn_pin()}
      description={m.settings_vpn_pin_desc({
        name: extension.name,
        max: webext.MAX_PINNED,
      })}
    >
      <Switch
        label={m.settings_vpn_pin_label({ name: extension.name })}
        labelHidden
        checked={extension.pinned}
        disabled={!extension.enabled || !canPin(extension)}
        onchange={(value) => void webext.setPinned(extension.id, value)}
      />
    </SettingsRow>
  {/each}
  {#if installed.length === 0}
    <SettingsRow settingId="vpn-none" title={m.settings_vpn_none_installed()}>
      <span></span>
    </SettingsRow>
  {/if}
  {#if !IS_MAC && offered.length > 0}
    <SettingsRow settingId="vpn-add" title={m.settings_vpn_add()}>
      <div class="controls">
        <Select
          label={m.settings_vpn_add()}
          labelHidden
          options={offered.map((vpn) => ({ value: vpn.id, label: vpn.name }))}
          value={choice}
          onchange={(value) => (picked = value)}
        />
        <Button size="compact" variant="primary" onclick={add}>{m.action_add()}</Button>
      </div>
    </SettingsRow>
  {/if}
</SettingsGroup>

<style>
  .controls {
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
