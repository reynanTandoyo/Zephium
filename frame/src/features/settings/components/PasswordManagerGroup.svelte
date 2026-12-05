<script lang="ts">
  import { commands } from "$shared/ipc/bindings";
  import { PASSWORD_MANAGERS, isPasswordManager, passwordManagerListing } from "$domain/extensions";
  import { surface } from "$domain/surface";
  import { webext } from "$domain/webext";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import * as m from "$shared/i18n/messages";
  import PasswordManagerCard from "./PasswordManagerCard.svelte";
  import PasswordManagerPicker from "./PasswordManagerPicker.svelte";

  const KEEPASSXC = "oboonakemofpalcgghocfoadofidjkkk";

  let installed = $derived(webext.list().filter((extension) => isPasswordManager(extension.id)));
  let offered = $derived(
    PASSWORD_MANAGERS.filter(
      (manager) => !installed.some((extension) => extension.id === manager.id),
    ),
  );
  let anyEnabled = $derived(installed.some((extension) => extension.enabled));
  let hasKeePassXC = $derived(installed.some((extension) => extension.id === KEEPASSXC));

  const canPin = (extension: { pinned: boolean }) =>
    extension.pinned || webext.pinnedCount() < webext.MAX_PINNED;

  function pinReason(name: string): string {
    const full = m.settings_passwords_pin_desc({ name, max: webext.MAX_PINNED });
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

  // Zephium installs from the store page with the normal review; this only
  // opens that page.
  function add(id: string) {
    if (!isPasswordManager(id)) return;
    void commands.browserOpenUrl(passwordManagerListing(id), true);
    void surface.close();
  }
</script>

<SettingsGroup title={m.settings_passwords_title()}>
  <SettingsRow
    settingId="password-managers-master"
    title={m.settings_passwords_master()}
    description={m.settings_passwords_master_desc()}
  >
    <Switch
      label={m.settings_passwords_master()}
      labelHidden
      checked={anyEnabled}
      disabled={installed.length === 0}
      onchange={toggleAll}
    />
  </SettingsRow>

  <div class="pm-body">
    {#if installed.length === 0}
      <p class="pm-empty">{m.settings_passwords_none_installed()}</p>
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
      <div class="pm-item" role="listitem">
        <PasswordManagerPicker {offered} onpick={add} />
      </div>
    </div>

    {#if hasKeePassXC}
      <p class="pm-note">{m.settings_passwords_keepassxc_note()}</p>
    {/if}
  </div>
</SettingsGroup>

<style>
  .pm-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px 16px 16px;
  }

  .pm-empty,
  .pm-note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-caption);
    line-height: 1.45;
  }

  .pm-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, 168px);
    gap: 12px;
    justify-content: start;
  }

  .pm-item {
    display: flex;
  }
</style>
