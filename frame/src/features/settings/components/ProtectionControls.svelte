<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { onMount } from "svelte";
  import { commands } from "$shared/ipc/bindings";
  import { blocker } from "$domain/blocker";
  import { formatDate } from "$domain/time";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import Button from "$shared/ui/Button";
  import PreferenceSwitch from "./PreferenceSwitch.svelte";
  import ProtectionView from "./ProtectionView.svelte";
  import Select from "$shared/ui/Select";
  import { preferences } from "$domain/preferences";
  import { fields } from "../lib/catalog";

  const OPTIONAL_LISTS = [
    "blocker.list.annoyances",
    "blocker.list.social",
    "blocker.list.malware",
    "blocker.list.adguard_extra",
    "blocker.list.ublock_extra",
  ] as const;

  let status = $derived(blocker.status());
  let busy = $state(false);
  let message = $state("");
  let standing = $derived(
    status.protection === "pending"
      ? m.settings_protection_starting()
      : status.protection === "active"
        ? m.settings_protection_active()
        : status.protection === "disabled"
          ? m.settings_protection_off()
          : m.settings_protection_attention(),
  );
  const LISTS_OLD_AFTER = 7 * 24 * 60 * 60 * 1000;
  /** When the lists in use were made; null while nothing is known about them. */
  let listsMade = $derived.by(() => {
    const seconds = Number(status.source_package_created_unix ?? 0);
    return seconds > 0 ? new Date(seconds * 1000) : null;
  });
  let listsOld = $derived(!!listsMade && Date.now() - listsMade.getTime() > LISTS_OLD_AFTER);
  // The cookie banner choice (T-1488) replaces the old cookie list switch. Only
  // this one value is written; the engine derives the cookie list from it.
  const banners = fields["blocker.cookie_banners"];
  let bannerOptions = $derived(
    banners.options.map((option) => ({ value: option.value, label: option.label() })),
  );
  let storedBanners = $derived(preferences.value("blocker.cookie_banners"));
  // A stored value the choice does not know shows as the default.
  let shownBanners = $derived(
    bannerOptions.some((option) => option.value === storedBanners)
      ? storedBanners
      : banners.initial,
  );
  /** Switched-on lists that are not part of the protection right now (T-1235). */
  let unused = $state.raw<string[]>([]);
  $effect(() => {
    // Asked again whenever the policy changes: a list may have arrived.
    void status.projection_revision;
    void (async () => commands.blockerUnusedLists())().then(
      (keys) => (unused = keys ?? []),
      () => {},
    );
  });
  onMount(() => {
    void blocker.refresh();
  });
  async function change(action: () => Promise<blocker.BlockerMutationResult>) {
    if (busy) return;
    busy = true;
    message = "";
    try {
      const result = await action();
      if (result.state === "pending") message = m.settings_protection_change_pending();
      else if (
        result.state !== "processed" ||
        !["applied", "no_op"].includes(result.disposition.outcome)
      )
        message = m.settings_protection_change_failed();
    } finally {
      busy = false;
    }
  }
</script>

<SettingsGroup title={m.settings_protection()} description={m.settings_protection_help()}>
  <SettingsRow
    title={m.settings_protection_enabled()}
    description={standing}
    settingId="privacy.blocking"
  >
    <Switch
      label={m.settings_protection_enabled()}
      labelHidden
      checked={status.desired_enabled === true}
      disabled={busy ||
        status.preference !== "authoritative" ||
        status.protection === "pending" ||
        (status.desired_enabled !== true && !status.can_enable)}
      onchange={(enabled) => void change(() => blocker.setEnabled(enabled))}
    />
  </SettingsRow>
  <SettingsRow
    title={m.settings_protection_lists()}
    description={m.settings_protection_lists_help()}
  >
    <Button
      disabled={busy || !status.can_refresh_sources}
      onclick={() => void change(blocker.refreshSources)}
      >{status.source_phase === "refreshing"
        ? m.settings_protection_updating()
        : m.settings_protection_check_updates()}</Button
    >
  </SettingsRow>
  {#if listsMade}
    <p class="feedback" class:old={listsOld}>
      {listsOld
        ? m.settings_protection_lists_old({ date: formatDate(listsMade) })
        : m.settings_protection_lists_from({ date: formatDate(listsMade) })}
    </p>
  {/if}
  {#if status.retryable && status.desired_generation}
    <SettingsRow
      title={m.settings_protection_retry()}
      description={m.settings_protection_retry_help()}
      ><Button
        disabled={busy}
        onclick={() => {
          if (status.desired_generation)
            void change(() => blocker.retry(status.desired_generation!));
        }}>{m.settings_protection_retry_action()}</Button
      ></SettingsRow
    >
  {/if}
  {#if message}<p class="feedback" role="status">{message}</p>{/if}
  <SettingsRow
    settingId="blocker.cookie_banners"
    title={banners.label()}
    description={banners.description()}
  >
    <Select
      label={banners.label()}
      labelHidden
      value={shownBanners}
      disabled={preferences.saving()}
      options={bannerOptions}
      steady
      onchange={(next) => void preferences.set("blocker.cookie_banners", next)}
    />
  </SettingsRow>
  {#each OPTIONAL_LISTS as list (list)}
    <PreferenceSwitch
      id={list}
      preference={list}
      description={unused.includes(list) ? m.blocker_list_unused() : undefined}
    />
  {/each}
  <PreferenceSwitch id="privacy.strip-tracking" preference="privacy.strip-tracking" />
</SettingsGroup>

<ProtectionView />

<style>
  .feedback {
    margin: 12px 18px;
    color: var(--color-muted);
    font-size: var(--text-body);
  }

  .feedback.old {
    color: var(--color-danger);
  }
</style>
