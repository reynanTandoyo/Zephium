<script lang="ts">
  import { commands } from "$shared/ipc/bindings";
  import { PASSWORD_MANAGERS, isPasswordManager, passwordManagerListing } from "$domain/extensions";
  import { surface } from "$domain/surface";
  import { webext } from "$domain/webext";
  import Button from "$shared/ui/Button";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import * as m from "$shared/i18n/messages";

  const KEEPASSXC = "oboonakemofpalcgghocfoadofidjkkk";

  let installed = $derived(webext.list().filter((extension) => isPasswordManager(extension.id)));
  let offered = $derived(
    PASSWORD_MANAGERS.filter(
      (manager) => !installed.some((extension) => extension.id === manager.id),
    ),
  );
  let picked = $state("");
  let choice = $derived(offered.some((manager) => manager.id === picked) ? picked : offered[0]?.id);
  // Removal deletes the extension's data, so it asks for a second click.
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

  // Zephium installs from the store page with the normal review; this only
  // opens that page.
  function add() {
    if (!choice || !isPasswordManager(choice)) return;
    void commands.browserOpenUrl(passwordManagerListing(choice), true);
    void surface.close();
  }
</script>

<SettingsGroup title={m.settings_passwords_title()}>
  {#each installed as extension (extension.id)}
    <SettingsRow
      settingId="password-manager-{extension.id}"
      title={m.settings_passwords_use({ name: extension.name })}
      description={extension.id === KEEPASSXC
        ? m.settings_passwords_keepassxc_note()
        : m.settings_passwords_use_desc()}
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
          label={m.settings_passwords_use({ name: extension.name })}
          labelHidden
          checked={extension.enabled}
          onchange={(value) => void webext.setEnabled(extension.id, value)}
        />
      </div>
    </SettingsRow>
    <!-- Always there, off while the manager is off, so no row comes or goes. -->
    <SettingsRow
      settingId="password-manager-pin-{extension.id}"
      title={m.settings_passwords_pin()}
      description={m.settings_passwords_pin_desc({
        name: extension.name,
        max: webext.MAX_PINNED,
      })}
    >
      <Switch
        label={m.settings_passwords_pin_label({ name: extension.name })}
        labelHidden
        checked={extension.pinned}
        disabled={!extension.enabled || !canPin(extension)}
        onchange={(value) => void webext.setPinned(extension.id, value)}
      />
    </SettingsRow>
  {/each}
  {#if installed.length === 0}
    <SettingsRow settingId="password-manager-none" title={m.settings_passwords_none_installed()}>
      <span></span>
    </SettingsRow>
  {/if}
  {#if offered.length > 0}
    <SettingsRow settingId="password-manager-add" title={m.settings_passwords_add()}>
      <div class="controls">
        <Select
          label={m.settings_passwords_add()}
          labelHidden
          options={offered.map((manager) => ({ value: manager.id, label: manager.name }))}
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
