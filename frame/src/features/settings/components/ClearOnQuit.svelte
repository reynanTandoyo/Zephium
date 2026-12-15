<script lang="ts">
  import { preferences } from "$domain/preferences";
  import { tabs } from "$domain/tabs";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Checkbox from "$shared/ui/Checkbox";
  import Field from "$shared/ui/Field";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";

  type ClearOnQuitKind = "cookies" | "history" | "cache" | "site-data" | "downloads";
  interface ClearOnQuitRule {
    kinds: ClearOnQuitKind[];
    sites: string[];
  }
  type ClearOnQuitMap = Record<string, ClearOnQuitRule>;

  const ALL_KINDS: ReadonlyArray<{ kind: ClearOnQuitKind; label: () => string }> = [
    { kind: "cookies", label: m.privacy_clear_cookies },
    { kind: "history", label: m.privacy_clear_history },
    { kind: "cache", label: m.privacy_clear_cache },
    { kind: "site-data", label: m.privacy_clear_on_quit_site_data },
    { kind: "downloads", label: m.privacy_clear_downloads },
  ];

  let siteInput = $state("");

  function parseMap(raw: string): ClearOnQuitMap {
    if (!raw) return {};
    try {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        return parsed as ClearOnQuitMap;
      }
    } catch {
      // Ignore malformed stored value; saving overwrites with a valid map.
    }
    return {};
  }

  let profileId = $derived(tabs.profile()?.id ?? "");
  let allRules = $derived(parseMap(preferences.value("privacy.clear-on-quit")));
  let rule = $derived<ClearOnQuitRule>(
    profileId && allRules[profileId]
      ? {
          kinds: Array.isArray(allRules[profileId].kinds) ? allRules[profileId].kinds : [],
          sites: Array.isArray(allRules[profileId].sites) ? allRules[profileId].sites : [],
        }
      : { kinds: [], sites: [] },
  );
  let enabled = $derived(rule.kinds.length > 0 || rule.sites.length > 0);

  function saveRule(next: ClearOnQuitRule) {
    if (!profileId) return;
    const copy: ClearOnQuitMap = { ...allRules };
    if (next.kinds.length === 0 && next.sites.length === 0) {
      delete copy[profileId];
    } else {
      copy[profileId] = next;
    }
    const encoded = Object.keys(copy).length === 0 ? "" : JSON.stringify(copy);
    void preferences.set("privacy.clear-on-quit", encoded);
  }

  function toggleEnabled(on: boolean) {
    if (on) {
      saveRule({ kinds: ["cookies", "history"], sites: rule.sites });
    } else {
      saveRule({ kinds: [], sites: [] });
    }
  }

  function toggleKind(kind: ClearOnQuitKind, checked: boolean) {
    const kinds = checked
      ? rule.kinds.includes(kind)
        ? rule.kinds
        : [...rule.kinds, kind]
      : rule.kinds.filter((item) => item !== kind);
    saveRule({ kinds, sites: rule.sites });
  }

  function normalizeSite(raw: string): string | null {
    const trimmed = raw.trim().toLowerCase();
    if (!trimmed) return null;
    try {
      const url = trimmed.includes("://") ? new URL(trimmed) : new URL(`https://${trimmed}`);
      const host = url.hostname.replace(/^www\./, "").replace(/\.$/, "");
      return host && host.includes(".") ? host : null;
    } catch {
      return null;
    }
  }

  function addSite() {
    const host = normalizeSite(siteInput);
    if (!host) return;
    if (!rule.sites.includes(host)) {
      saveRule({ kinds: rule.kinds, sites: [...rule.sites, host] });
    }
    siteInput = "";
  }

  function removeSite(host: string) {
    saveRule({ kinds: rule.kinds, sites: rule.sites.filter((item) => item !== host) });
  }
</script>

<div data-setting="privacy.clear-on-quit">
  <SettingsRow
    settingId="privacy.clear-on-quit"
    title={m.privacy_clear_on_quit()}
    description={m.privacy_clear_on_quit_help()}
  >
    <Switch
      label={m.privacy_clear_on_quit()}
      labelHidden
      checked={enabled}
      disabled={!profileId || preferences.saving()}
      onchange={toggleEnabled}
    />
  </SettingsRow>
  {#if enabled}
    <div class="clear-on-quit-body">
      <div class="clear-on-quit-kinds">
        {#each ALL_KINDS as item (item.kind)}
          <Checkbox
            label={item.label()}
            checked={rule.kinds.includes(item.kind)}
            disabled={preferences.saving()}
            onchange={(checked) => toggleKind(item.kind, checked)}
          />
        {/each}
      </div>
      <div class="clear-on-quit-sites">
        <form
          class="clear-on-quit-site-form"
          onsubmit={(event) => {
            event.preventDefault();
            addSite();
          }}
        >
          <Field
            label={m.privacy_clear_on_quit_sites()}
            placeholder={m.privacy_clear_on_quit_sites_placeholder()}
            bind:value={siteInput}
          />
          <Button type="submit" disabled={!normalizeSite(siteInput) || preferences.saving()}>
            {m.privacy_clear_on_quit_sites_add()}
          </Button>
        </form>
        {#if rule.sites.length > 0}
          <ul class="clear-on-quit-site-list">
            {#each rule.sites as site (site)}
              <li>
                <span>{site}</span>
                <Button
                  variant="ghost"
                  disabled={preferences.saving()}
                  onclick={() => removeSite(site)}
                >
                  {m.privacy_clear_on_quit_sites_remove()}
                </Button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .clear-on-quit-body {
    display: grid;
    gap: 14px;
    padding: 0 18px 14px;
  }

  .clear-on-quit-kinds {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 10px;
  }

  .clear-on-quit-sites {
    display: grid;
    gap: 8px;
  }

  .clear-on-quit-site-form {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }

  .clear-on-quit-site-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }

  .clear-on-quit-site-list li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: var(--text-body);
  }
</style>
