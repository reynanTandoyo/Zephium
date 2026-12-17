<script lang="ts">
  import { untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { tabs } from "$domain/tabs";
  import {
    DownloadSession,
    SPEED_LIMIT_CHOICES_KIB,
    displayDirectory,
    formatDownloadBytes,
  } from "$domain/downloads";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Button from "$shared/ui/Button";
  import Select from "$shared/ui/Select";
  import Switch from "$shared/ui/Switch";
  const options = [
    { value: "", label: m.pref_downloads_speed_limit_off() },
    ...SPEED_LIMIT_CHOICES_KIB.map((kib) => ({
      value: String(kib),
      label: m.pref_downloads_speed_limit_value({
        amount: formatDownloadBytes(String(kib * 1024)),
      }),
    })),
  ];
  let profile = $derived(tabs.profile()?.id ?? "unbound");
  let session = $state.raw(untrack(() => new DownloadSession(profile)));
  let limit = $derived(String(session.preferences?.speed_limit_kib ?? ""));
  $effect(() => {
    const next = new DownloadSession(profile);
    session = next;
    void next.perform({ kind: "preferences" });
    return () => next.stop();
  });
</script>

<SettingsGroup
  title={m.section_downloads()}
  description={session.error === "unsupported"
    ? m.download_error_unsupported()
    : session.error
      ? m.download_error_unavailable()
      : undefined}
>
  <SettingsRow
    settingId="downloads.path"
    title={m.pref_downloads_path()}
    description={session.preferences?.directory
      ? displayDirectory(session.preferences.directory)
      : session.preferences || session.error
        ? m.download_default_directory()
        : m.download_settings_loading()}
  >
    <Button
      disabled={session.busy || !session.preferences || !session.supported}
      onclick={() => void session.perform({ kind: "choose_directory" })}
      >{m.settings_choose_folder()}</Button
    >
  </SettingsRow>
  <SettingsRow
    settingId="downloads.ask"
    title={m.pref_downloads_ask()}
    description={session.siteDownloadsRequireConfirmation
      ? m.download_windows_confirmation_help()
      : m.pref_downloads_ask_help()}
  >
    <Switch
      label={m.pref_downloads_ask()}
      labelHidden
      checked={session.siteDownloadsRequireConfirmation ||
        (session.preferences?.ask_destination ?? false)}
      disabled={session.busy ||
        !session.preferences ||
        !session.supported ||
        session.siteDownloadsRequireConfirmation}
      onchange={(enabled) => void session.perform({ kind: "set_ask_destination", enabled })}
    />
  </SettingsRow>
  {#if session.supported}
    <SettingsRow
      settingId="downloads.boost"
      title={m.pref_downloads_boost()}
      description={m.pref_downloads_boost_help()}
    >
      <Switch
        label={m.pref_downloads_boost()}
        labelHidden
        checked={!(session.preferences?.booster_off ?? false)}
        disabled={session.busy || !session.preferences}
        onchange={(enabled) => void session.perform({ kind: "set_booster", enabled })}
      />
    </SettingsRow>
    <SettingsRow
      settingId="downloads.speed-limit"
      title={m.pref_downloads_speed_limit()}
      description={m.pref_downloads_speed_limit_help()}
    >
      <Select
        label={m.pref_downloads_speed_limit()}
        labelHidden
        steady
        {options}
        value={limit}
        disabled={session.busy || !session.preferences || session.preferences.booster_off}
        onchange={(next) =>
          void session.perform({
            kind: "set_speed_limit",
            kib_per_second: next === "" ? null : Number(next),
          })}
      />
    </SettingsRow>
  {/if}
</SettingsGroup>
