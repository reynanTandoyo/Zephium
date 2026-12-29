<script lang="ts">
  import LazyView from "$shared/ui/LazyView";
  import { tick, onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import {
    effectiveSection,
    pageOf,
    searchSettings,
    shownPages,
    type SettingsSection,
  } from "../lib/settings-model";
  import * as state from "../lib/settings-state.svelte";
  import NewTabPage from "./sections/NewTabPage.svelte";
  import Icon from "$shared/ui/Icon";
  import { ArrowRight01Icon, Search01Icon } from "@hugeicons/core-free-icons";
  import EmptyState from "$shared/ui/EmptyState";
  import Button from "$shared/ui/Button";
  import SegmentedControl from "$shared/ui/SegmentedControl";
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
    ask: () => import("./sections/AskPage.svelte"),
    websites: () => import("./sections/WebsitesPage.svelte"),
    passwords: () => import("./sections/PasswordsPage.svelte"),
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
  let current = $derived(effectiveSection(state.section()));
  let page = $derived(pageOf(current.id));
  /** Where a search result stands: the page, and its tab when it has some. */
  function placeOf(part: string) {
    const found = shownPages().find((entry) => entry.parts.some((section) => section.id === part));
    const tab = found && found.parts.length > 1 ? found.parts.find((s) => s.id === part) : null;
    return [found?.title(), tab?.title()]
      .filter((name, at, all) => name && all.indexOf(name) === at)
      .join(" · ");
  }
  function openTab(part: string) {
    state.showPart(part as SettingsSection);
    content.scrollTop = 0;
  }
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
      {#key state.query() ? "search" : page.id}<div class="settings-view">
          <header class="settings-page-heading">
            <h1 tabindex="-1">
              {state.query() ? m.settings_search_results() : page.title()}
            </h1>
            {#if !state.query() && page.parts.length > 1}
              <!-- Every tab's description shares one cell, so it is as tall as
                   the longest and the tabs below keep their place (DEC-022). -->
              <p class="settings-descriptions">
                {#each page.parts as part (part.id)}
                  <span
                    class:unshown={part.id !== current.id}
                    aria-hidden={part.id !== current.id ? "true" : undefined}
                    >{part.description()}</span
                  >
                {/each}
              </p>
            {:else if !state.query() && current.description()}<p>{current.description()}</p>{/if}
          </header>
          {#if !state.query() && page.parts.length > 1}<div class="settings-tabs">
              <SegmentedControl
                label={page.title()}
                size="compact"
                options={page.parts.map((part) => ({ value: part.id, label: part.title() }))}
                value={current.id}
                onchange={openTab}
              />
            </div>{/if}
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
                      ><span class="settings-result-section">{placeOf(result.section)}</span><strong
                        >{result.label()}</strong
                      ><small>{result.description()}</small></span
                    ><Icon icon={ArrowRight01Icon} size={16} /></button
                  >{/each}
              </div>{/if}
          {:else if current.id === "newtab"}<NewTabPage />
          {:else if loader}{#key current.id}<LazyView
                {loader}
                loadingLabel={m.surface_loading()}
                failureLabel={m.surface_render_failed()}
                retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
              >{/key}{/if}
        </div>{/key}
      <span class="sr-only" role="status">{preferences.saving() ? m.settings_saving() : ""}</span>
    </div>
  </div>
</section>

<style>
  .settings-descriptions {
    display: grid;
  }

  .settings-descriptions > span {
    grid-area: 1 / 1;
  }

  .unshown {
    visibility: hidden;
  }

  /* One line of tabs under the title; a narrow window or long words scroll it
     sideways, so the page below never moves. */
  .settings-tabs {
    margin-block: -14px 26px;
    overflow: auto hidden;
    scrollbar-width: none;
  }
</style>
