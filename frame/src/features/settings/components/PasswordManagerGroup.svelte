<script lang="ts">
  import { commands } from "$shared/ipc/bindings";
  import {
    PASSWORD_MANAGERS,
    extensions,
    isPasswordManager,
    passwordManagerListing,
  } from "$domain/extensions";
  import { surface } from "$domain/surface";
  import { tabs } from "$domain/tabs";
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

  let openFailure = $state<string | null>(null);
  let opening = $state<string | null>(null);

  // The popup hangs from the manager's pinned button, else from the tray at
  // the address field, else from the top of the window.
  function popupAnchor(installId: string): DOMRect {
    const target =
      document.querySelector<HTMLElement>(`[data-pinned-extension="${installId}"]`) ??
      document.querySelector<HTMLElement>("[data-tray-tools]");
    return target?.getBoundingClientRect() ?? new DOMRect(window.innerWidth - 120, 8, 32, 32);
  }

  // Opens the manager's popup on the active tab through the same path as its
  // pinned button. Settings closes first so the popup is not behind it; with
  // nothing to open yet (no tab, not started) it says so and stays.
  async function open(id: string) {
    if (opening !== null) return;
    openFailure = null;
    const profileId = tabs.profile()?.id ?? null;
    const tabId = tabs.activeId();
    const action = extensions
      .activeActions(profileId, tabId)
      .find((candidate) => webext.byInstall(candidate.runtime.install_id)?.id === id);
    if (profileId === null || tabId === null || action === undefined || !action.enabled) {
      openFailure = id;
      return;
    }
    opening = id;
    try {
      await surface.close();
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
      await extensions.invoke(profileId, tabId, action, popupAnchor(action.runtime.install_id));
    } finally {
      opening = null;
    }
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
      title={extension.name}
      description={extension.id === KEEPASSXC ? m.settings_passwords_keepassxc_note() : undefined}
    >
      <div class="controls">
        {#if extension.enabled}
          <Button
            size="compact"
            variant="primary"
            disabled={opening !== null}
            onclick={() => void open(extension.id)}>{m.settings_passwords_open()}</Button
          >
        {/if}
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
          label={extension.name}
          labelHidden
          checked={extension.enabled}
          onchange={(value) => void webext.setEnabled(extension.id, value)}
        />
      </div>
    </SettingsRow>
    {#if extension.enabled}
      <SettingsRow
        settingId="password-manager-pin-{extension.id}"
        title={m.settings_passwords_pin({ name: extension.name })}
        description={openFailure === extension.id
          ? m.settings_passwords_open_unavailable({ name: extension.name })
          : !canPin(extension)
            ? m.webext_pin_full()
            : undefined}
      >
        <Switch
          label={m.settings_passwords_pin({ name: extension.name })}
          labelHidden
          checked={extension.pinned}
          disabled={!canPin(extension)}
          onchange={(value) => void webext.setPinned(extension.id, value)}
        />
      </SettingsRow>
    {/if}
  {/each}
  {#if installed.length > 0}
    <SettingsRow settingId="password-manager-where" title={m.settings_passwords_where()}>
      <span></span>
    </SettingsRow>
  {/if}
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
