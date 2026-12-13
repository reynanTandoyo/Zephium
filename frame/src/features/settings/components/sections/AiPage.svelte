<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import {
    commands,
    type AssistSandboxStatusV1,
    type WorkModelEntry,
    type WorkModelRole,
  } from "$shared/ipc/bindings";
  import { preferences } from "$domain/preferences";
  import { tabs } from "$domain/tabs";
  import {
    AiApps,
    ModelsSession,
    appProviders,
    entryLabel,
    entryOf,
    isApp,
    offeredProviders,
    pickerGroups,
    providerName,
    usable,
  } from "$domain/ai";
  import AiAppRow, { type AiAppView } from "$shared/ui/AiAppRow";
  import Button from "$shared/ui/Button";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import { fields } from "../../lib/catalog";
  import AiProviderRow from "../AiProviderRow.svelte";
  import AiVoiceRow from "../AiVoiceRow.svelte";
  import AutoSendConfirm from "../AutoSendConfirm.svelte";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";
  import WorkDecisions from "../WorkDecisions.svelte";

  let profile = $derived(tabs.profile());
  let session = $state.raw<ModelsSession | null>(null);
  $effect(() => {
    const id = profile && profile.kind !== "incognito" ? profile.id : null;
    if (!id) return;
    const owner = new ModelsSession(id);
    session = owner;
    void owner.start();
    return () => {
      owner.dispose();
      if (session === owner) session = null;
    };
  });

  const apps = new AiApps();
  onMount(() => {
    void apps.scan(false);
    return () => apps.dispose();
  });
  /** What a row shows while the scan has no answer: checking, or that it could not check. */
  const COULD_NOT_CHECK: AiAppView = {
    state: "unknown",
    version: null,
    install: { command: null, url: "" },
  };
  const rows = $derived(
    appProviders.map((provider) => {
      const app = apps.apps?.find((row) => row.provider === provider) ?? null;
      return { provider, app, view: app ?? (apps.unavailable ? COULD_NOT_CHECK : null) };
    }),
  );

  const models = $derived(session?.models ?? null);
  // The person's own server says which models it serves.
  $effect(() => {
    if (usable(models, "compatible")) void session?.listEndpoint();
  });
  const AUTO = "auto";
  let expanded = $state(false);
  const roles: {
    role: Exclude<WorkModelRole, "decision">;
    title: () => string;
    description: () => string;
  }[] = [
    { role: "lead", title: m.ai_role_lead, description: m.ai_role_lead_desc },
    { role: "page", title: m.ai_role_page, description: m.ai_role_page_byok_desc },
    { role: "light", title: m.ai_role_light, description: m.ai_role_light_desc },
  ];
  const anyUsable = $derived(
    !!models && offeredProviders.some((provider) => usable(models, provider)),
  );
  const customUsable = $derived(usable(models, "compatible"));

  function label(entry: WorkModelEntry) {
    const provider = entry.model.provider;
    const note = [
      entry.supports.vision ? m.ai_capability_vision() : null,
      entry.supports.native_search ? m.ai_capability_search() : null,
      entry.recommended && entry.roles.includes("light") ? m.ai_capability_fast() : null,
    ]
      .filter(Boolean)
      .join(" · ");
    const name = isApp(provider)
      ? entryLabel(entry)
      : provider === "anthropic" || provider === "deep_seek"
        ? entry.display_name
        : `${entry.display_name} · ${providerName(provider)}`;
    return note ? `${name} · ${note}` : name;
  }

  function options(role: Exclude<WorkModelRole, "decision">) {
    const effective = entryOf(models, models?.effective[role]);
    const automatic = {
      value: AUTO,
      label: effective ? m.ai_role_auto({ model: entryLabel(effective) }) : m.ai_role_auto_none(),
    };
    const offered = pickerGroups(models, role, [
      ...(session?.endpoint ?? []),
      ...(expanded ? (session?.more ?? []) : []),
    ]).ready.flatMap((group) => group.entries);
    return [automatic, ...offered.map((entry) => ({ value: entry.id, label: label(entry) }))];
  }

  // The Python sandbox row says whether Python was found. Rust refuses a run
  // when it was not, so the switch itself is never disabled; nothing is offered
  // to install or download.
  const sandboxField = fields["assist.sandbox_python"];
  let sandbox = $state.raw<AssistSandboxStatusV1 | null>(null);
  let sandboxAsked = 0;
  async function askSandbox() {
    const ask = ++sandboxAsked;
    let answer: AssistSandboxStatusV1;
    try {
      answer = await commands.assistSandboxStatus();
    } catch {
      answer = { state: "unsupported", version: null };
    }
    if (ask === sandboxAsked) sandbox = answer;
  }
  // On open, and again whenever the switch changes.
  $effect(() => {
    preferences.value("assist.sandbox_python");
    untrack(() => void askSandbox());
  });
  /** One line is reserved from the start (a no-break space), so the row never moves. */
  const sandboxNote = $derived(
    !sandbox
      ? " "
      : sandbox.state === "available"
        ? m.ask2_settings_python_found({ version: sandbox.version ?? "" })
        : sandbox.state === "python_missing"
          ? m.ask2_settings_python_missing()
          : m.ask2_settings_python_unsupported(),
  );

  // Ask Zephium: the compaction size, and the email switch behind its dialog.
  const tokens = fields["assist.auto_compact_tokens"];
  const tokenOptions = () =>
    tokens.options.map((option) => ({ value: option.value, label: option.label() }));
  const autoSend = fields["assist.auto_send_email"];
  /** The confirmation for turning email sending on; it floats over the group's rows. */
  let confirmingEmail = $state(false);
  /** Remounting the switch shows what is stored: a switch never shows an unsaved on. */
  let emailSwitchKey = $state(0);
  let emailSlot: HTMLElement | undefined = $state();

  function refocusEmailSwitch() {
    void tick().then(() => emailSlot?.querySelector<HTMLElement>('[role="switch"]')?.focus());
  }

  /** Off is written at once. On opens the dialog and writes nothing until its Turn on. */
  function emailSwitched(next: boolean) {
    if (!next) {
      confirmingEmail = false;
      void preferences.set("assist.auto_send_email", "false");
      return;
    }
    confirmingEmail = true;
    emailSwitchKey += 1;
  }

  function confirmEmail() {
    confirmingEmail = false;
    void preferences.set("assist.auto_send_email", "true");
    refocusEmailSwitch();
  }

  function cancelEmail() {
    confirmingEmail = false;
    emailSwitchKey += 1;
    refocusEmailSwitch();
  }
</script>

<svelte:window onfocus={() => apps.returned()} />

{#if !profile || profile.kind === "incognito"}<p class="ai-note">{m.work_regular_profile()}</p>
{:else if session?.unavailable && !models}<p class="ai-note" role="alert">{m.ai_unavailable()}</p>
{:else}
  {#if !anyUsable}<p class="ai-note">{m.ai_start_apps()}</p>{/if}

  <SettingsGroup title={m.ai_apps_group()} description={m.ai_apps_note()}>
    {#each rows as row (row.provider)}<AiAppRow
        provider={row.provider}
        name={providerName(row.provider)}
        app={row.view}
        busy={!!row.app && apps.busy === row.app.app}
        failed={!!row.app && apps.failed === row.app.app}
        oninstall={() => row.app && void apps.install(row.app.app)}
        onsignin={() => row.app && void apps.signIn(row.app.app)}
      />{/each}
    <div class="check">
      <Button size="compact" pending={apps.scanning} onclick={() => void apps.scan(true)}
        >{m.ai_apps_check_again()}</Button
      >
    </div>
  </SettingsGroup>

  <SettingsGroup title={m.ai_endpoint_group()} description={m.ai_endpoint_note()}>
    {#if session}<AiProviderRow {session} provider="compatible" />{/if}
  </SettingsGroup>

  <SettingsGroup
    title={m.ai_roles_group()}
    description={anyUsable ? m.ai_roles_note_apps() : m.ai_roles_none_apps()}
  >
    {#each roles as row (row.role)}
      <SettingsRow title={row.title()} description={row.description()}
        >{#key session?.fault?.action === `choose:${row.role}` ? session.fault : null}<Select
            label={row.title()}
            labelHidden
            options={options(row.role)}
            value={models?.chosen[row.role] ?? AUTO}
            disabled={!anyUsable || !!session?.busy}
            onchange={(value) => void session?.choose(row.role, value === AUTO ? null : value)}
          />{/key}</SettingsRow
      >
      {#if session?.fault?.action === `choose:${row.role}`}<p class="ai-note" role="alert">
          {m.work_model_failed()}
        </p>{/if}
    {/each}
    {#if customUsable}<div class="more">
        <Button
          size="compact"
          pending={session?.listingMore}
          onclick={() => {
            expanded = true;
            void session?.listMore(["compatible"]);
          }}>{m.ai_more_models()}</Button
        >
      </div>{/if}
    {#if session?.fault?.action === "more"}<p class="ai-note" role="alert">
        {m.ai_more_failed()}
      </p>{/if}
  </SettingsGroup>
  <AiVoiceRow />
  <WorkDecisions profile={profile.id} />
  <SettingsGroup title={m.ask2_settings_group()} description={m.ask2_settings_group_note()}>
    <div class="notice-slot">
      {#if confirmingEmail}<div class="notice-card">
          <AutoSendConfirm onconfirm={confirmEmail} oncancel={cancelEmail} />
        </div>{/if}
    </div>
    <PreferenceSelect id="assist.permission_mode" preference="assist.permission_mode" />
    <PreferenceSelect id="assist.font-size" preference="assist.font-size" placement="below" />
    <PreferenceSwitch id="assist.auto_compact" preference="assist.auto_compact" />
    <SettingsRow
      settingId="assist.auto_compact_tokens"
      title={tokens.label()}
      description={tokens.description()}
      ><Select
        label={tokens.label()}
        labelHidden
        value={preferences.value("assist.auto_compact_tokens")}
        disabled={preferences.saving() || preferences.value("assist.auto_compact") !== "true"}
        options={tokenOptions()}
        onchange={(value) => void preferences.set("assist.auto_compact_tokens", value)}
      /></SettingsRow
    >
    <PreferenceSwitch
      id="assist.sandbox_python"
      preference="assist.sandbox_python"
      description={`${sandboxField.description()}\n${sandboxNote}`}
    />
    <SettingsRow
      settingId="assist.auto_send_email"
      title={autoSend.label()}
      description={autoSend.description()}
      ><div class="switch-slot" bind:this={emailSlot}>
        {#key emailSwitchKey}<Switch
            label={autoSend.label()}
            labelHidden
            checked={preferences.value("assist.auto_send_email") === "true"}
            disabled={preferences.saving()}
            onchange={emailSwitched}
          />{/key}
      </div></SettingsRow
    >
  </SettingsGroup>
{/if}

<style>
  .ai-note {
    margin: 0 16px;
    font-size: var(--text-label);
    line-height: 1.5;
    color: var(--color-muted);
  }

  .more,
  .check {
    padding: 12px 14px;
  }

  .check {
    display: flex;
    justify-content: flex-end;
    border-top: 1px solid var(--color-border);
  }

  /* Zero height: the confirmation floats over the group's rows and never
     pushes them (notices over the list, docs/fork-ui-rules.md). */

  /* The sandbox description has a second line for the Python state. */
  :global([data-setting="assist.sandbox_python"] .ui-settings-copy p) {
    white-space: pre-line;
  }

  .notice-slot {
    position: relative;
    block-size: 0;
  }

  .notice-card {
    position: absolute;
    inset-inline: 12px;
    inset-block-start: 8px;
    z-index: 2;
    border-radius: var(--radius-card);
    background: var(--color-surface, canvas);
    box-shadow: var(--shadow-tile);
  }
</style>
