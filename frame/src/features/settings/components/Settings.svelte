<script lang="ts">
  import LazyView from "$shared/ui/LazyView";
  import { tick, onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import {
    effectiveSection,
    searchSettings,
    shownSections,
    type SettingsSection,
  } from "../lib/settings-model";
  import * as state from "../lib/settings-state.svelte";
  import NewTabPage from "./sections/NewTabPage.svelte";
  import Icon from "$shared/ui/Icon";
  import { ArrowRight01Icon, Search01Icon } from "@hugeicons/core-free-icons";
  import EmptyState from "$shared/ui/EmptyState";
  import Button from "$shared/ui/Button";
  const loaders = {
    appearance: () => import("./sections/AppearancePage.svelte"),
    colours: () => import("./sections/ColoursPage.svelte"),
    general: () => import("./sections/GeneralPage.svelte"),
    tabs: () => import("./sections/TabsPage.svelte"),
    profiles: () => import("./sections/ProfilesPage.svelte"),
    search: () => import("./sections/SearchPage.svelte"),
    privacy: () => import("./sections/PrivacyPage.svelte"),
    shortcuts: () => import("./sections/KeyboardPage.svelte"),
    notifications: () => import("./sections/NotificationsPage.svelte"),
    permissions: () => import("./sections/PermissionsPage.svelte"),
    features: () => import("./sections/FeaturesPage.svelte"),
    accounts: () => import("./sections/AccountsPage.svelte"),
    focus: () => import("./sections/FocusPage.svelte"),
    work: () => import("./sections/WorkPage.svelte"),
    ai: () => import("./sections/AiPage.svelte"),
    skills: () => import("./sections/SkillsPage.svelte"),
    memory: () => import("./sections/MemoryPage.svelte"),
    sites: () => import("./sections/SitesPage.svelte"),
    "mcp-server": () => import("./sections/McpServerPage.svelte"),
    mcp: () => import("./sections/ConnectionsPage.svelte"),
    mail: () => import("./sections/MailPage.svelte"),
    "mail-general": () => import("./sections/MailGeneralPage.svelte"),
    "mail-rules": () => import("./sections/MailRulesPage.svelte"),
    "mail-contacts": () => import("./sections/MailContactsPage.svelte"),
    "mail-encryption": () => import("./sections/MailEncryptionPage.svelte"),
    calendar: () => import("./sections/CalendarPage.svelte"),
    "calendar-time": () => import("./sections/CalendarTimePage.svelte"),
    "calendar-reminders": () => import("./sections/CalendarRemindersPage.svelte"),
    "calendar-meetings": () => import("./sections/CalendarMeetingsPage.svelte"),
    performance: () => import("./sections/PerformancePage.svelte"),
    about: () => import("./sections/AboutPage.svelte"),
  };
  // A page that is not offered (this build, or its feature is off) opens
  // Features instead, which is always there.
  let offered = $derived(shownSections());
  let current = $derived(effectiveSection(state.section()));
  let loader = $derived(current.id in loaders ? loaders[current.id as keyof typeof loaders] : null);
  let results = $derived(searchSettings(state.query()));
  let content: HTMLElement;
  let focusedRevision = -1;
  async function focusTarget() {
    const revision = state.selectionRevision();
    if (focusedRevision === revision) return;
    await tick();
    const target = state.highlighted();
    const row = target
      ? [...content.querySelectorAll<HTMLElement>("[data-setting]")].find(
          (element) => element.dataset.setting === target,
        )
      : null;
    if (target && !row) return;
    if (revision !== state.selectionRevision()) return;
    focusedRevision = revision;
    if (row) {
      content
        .querySelectorAll<HTMLElement>("[data-highlighted]")
        .forEach((element) => delete element.dataset.highlighted);
      row.dataset.highlighted = "true";
      row.tabIndex = -1;
      // Scroll inside `content` only: `scrollIntoView` also scrolls
      // `documentElement` when the target stays below center, sliding the
      // Settings sidebar header off the top.
      const bounds = content.getBoundingClientRect();
      const targetBounds = row.getBoundingClientRect();
      content.scrollTop +=
        targetBounds.top - bounds.top - (bounds.height - targetBounds.height) / 2;
      row.focus({ preventScroll: true });
    } else {
      content.scrollTop = 0;
      content.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true });
    }
  }
  $effect(() => {
    state.selectionRevision();
    state.section();
    state.highlighted();
    void focusTarget();
  });
  onMount(() => {
    const observer = new MutationObserver(() => {
      if (state.highlighted()) void focusTarget();
    });
    observer.observe(content, { childList: true, subtree: true });
    return () => observer.disconnect();
  });
</script>

<section class="settings-shell" aria-label={m.settings_title()}>
  <div class="settings-content scrolls" bind:this={content}>
    <div class="settings-page">
      {#key state.query() ? "search" : current.id}<div class="settings-view">
          <header class="settings-page-heading">
            <h1 tabindex="-1">
              {state.query() ? m.settings_search_results() : current.title()}
            </h1>
            {#if !state.query() && current.description()}<p>{current.description()}</p>{/if}
          </header>
          {#if preferences.saveFailed()}<div class="settings-feedback" role="alert">
              {m.settings_save_error()}
            </div>{/if}
          {#if state.query()}
            {#if results.length === 0}<EmptyState
                title={m.settings_no_results()}
                description={m.settings_no_results_desc()}
                >{#snippet icon()}<Icon
                    icon={Search01Icon}
                    size={24}
                  />{/snippet}{#snippet action()}<Button onclick={() => state.setQuery("")}
                    >{m.settings_clear_search()}</Button
                  >{/snippet}</EmptyState
              >
            {:else}<div class="settings-results">
                {#each results as result (result.id)}<button
                    type="button"
                    onclick={() => state.select(result.section as SettingsSection, result.target)}
                    ><span
                      ><span class="settings-result-section"
                        >{offered.find((section) => section.id === result.section)?.title()}</span
                      ><strong>{result.label()}</strong><small>{result.description()}</small></span
                    ><Icon icon={ArrowRight01Icon} size={16} /></button
                  >{/each}
              </div>{/if}
          {:else if current.id === "newtab"}<NewTabPage />
          {:else if loader}<LazyView
              {loader}
              loadingLabel={m.surface_loading()}
              failureLabel={m.surface_render_failed()}
              retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
            >{/if}
        </div>{/key}
      <span class="sr-only" role="status">{preferences.saving() ? m.settings_saving() : ""}</span>
    </div>
  </div>
</section>
