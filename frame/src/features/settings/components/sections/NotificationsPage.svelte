<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import { sitePermissions } from "$domain/permissions";
  import type { SitePermissionView } from "$shared/ipc/bindings";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";
  import PreferenceSelect from "../PreferenceSelect.svelte";

  let mailOn = $derived(preferences.enabled("mail"));
  let calendarOn = $derived(preferences.enabled("calendar"));
  let timeOn = $derived(preferences.enabled("time"));
  let workOn = $derived(preferences.aiEnabled());
  let hasSources = $derived(mailOn || calendarOn || timeOn || workOn);

  let sites = $state<SitePermissionView[]>([]);
  let busy = $state<string | null>(null);

  async function loadSites() {
    const view = await sitePermissions.list();
    if (!view) return;
    sites = view.entries.filter((entry) => entry.kind === "notifications");
  }

  onMount(() => {
    void loadSites();
  });

  async function toggleSite(entry: SitePermissionView, allowed: boolean) {
    busy = entry.origin;
    const ok = await sitePermissions.set(
      entry.origin,
      "notifications",
      allowed ? "allow" : "block",
    );
    if (ok) {
      sites = sites.map((item) =>
        item.origin === entry.origin ? { ...item, decision: allowed ? "allow" : "block" } : item,
      );
    }
    busy = null;
  }
</script>

<SettingsGroup title={m.section_notifications()}>
  <PreferenceSwitch id="notifications.enabled" preference="notifications.enabled" />
</SettingsGroup>

{#if hasSources}
  <SettingsGroup title={m.notifications_sources_title()}>
    {#if mailOn}
      <PreferenceSwitch id="mail.notifications" preference="mail.notifications" />
    {/if}
    {#if calendarOn}
      <PreferenceSwitch id="calendar.reminders" preference="calendar.reminders" />
      <PreferenceSelect id="calendar.default_reminder" preference="calendar.default_reminder" />
    {/if}
    {#if timeOn}
      <PreferenceSwitch id="focus.notifications" preference="focus.notifications" />
    {/if}
    {#if workOn}
      <PreferenceSwitch id="work.notifications" preference="work.notifications" />
    {/if}
  </SettingsGroup>
{/if}

<SettingsGroup title={m.notifications_sites_title()}>
  {#if sites.length === 0}
    <p class="empty">{m.notifications_sites_empty()}</p>
  {:else}
    {#each sites as entry (entry.origin)}
      <SettingsRow title={entry.origin}>
        <Switch
          label={entry.origin}
          checked={entry.decision === "allow"}
          disabled={busy === entry.origin}
          onchange={(checked) => void toggleSite(entry, checked)}
        />
      </SettingsRow>
    {/each}
  {/if}
</SettingsGroup>

<style>
  .empty {
    margin: 0;
    padding: 14px 16px;
    font-size: var(--text-caption);
    color: var(--color-ink-muted);
  }
</style>
