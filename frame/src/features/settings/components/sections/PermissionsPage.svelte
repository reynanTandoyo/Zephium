<!--
  Settings > Permissions (T-249): default policy (Allow / Ask / Never) for each
  permission kind the engine supports, plus a link to the per-site exceptions
  list on the same page (Websites).
-->
<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { sitePermissions } from "$domain/permissions";
  import type { SitePermissionKindView } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import { select } from "../../lib/settings-state.svelte";

  /** The kinds a default is applied to. Pop-ups, downloads and links to apps
   *  follow their own rules and are decided per website (T-1242). */
  const ALL_KINDS = [
    "camera",
    "microphone",
    "geolocation",
    "notifications",
    "clipboard_read",
    "midi",
    "sensors",
    "local_fonts",
    "automatic_downloads",
  ] as const satisfies readonly SitePermissionKindView[];
  type DefaultKind = (typeof ALL_KINDS)[number];

  type PermissionPref = `permissions.default.${DefaultKind}`;

  let supported = $state<readonly DefaultKind[]>(ALL_KINDS);

  onMount(() => {
    let live = true;
    void sitePermissions.list().then((view) => {
      if (!live || !view || view.kinds.length === 0) return;
      const available = new Set(view.kinds);
      supported = ALL_KINDS.filter((kind) => available.has(kind));
    });
    return () => {
      live = false;
    };
  });

  const prefFor = (kind: DefaultKind): PermissionPref => `permissions.default.${kind}`;
</script>

<SettingsGroup title={m.permissions_defaults_title()}>
  {#each supported as kind (kind)}
    {@const pref = prefFor(kind)}
    <PreferenceSelect id={pref} preference={pref} />
  {/each}
</SettingsGroup>

<SettingsGroup title={m.permissions_per_site_title()}>
  <SettingsRow title={m.permissions_per_site_title()} description={m.permissions_per_site_desc()}>
    <Button size="compact" variant="ghost" onclick={() => select("websites")}>
      {m.permissions_per_site_open()}
    </Button>
  </SettingsRow>
</SettingsGroup>
