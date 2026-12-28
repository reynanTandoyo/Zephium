<!--
  Settings > AI > Ask Zephium (T-1218): what Ask may do on its own, sending
  email first, and how its chats look and shrink.
-->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { commands, type AssistSandboxStatusV1 } from "$shared/ipc/bindings";
  import { preferences } from "$domain/preferences";
  import { tabs } from "$domain/tabs";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import { fields } from "../../lib/catalog";
  import AutoSendAccounts from "../AutoSendAccounts.svelte";
  import AutoSendConfirm from "../AutoSendConfirm.svelte";
  import PreferenceSelect from "../PreferenceSelect.svelte";
  import PreferenceSwitch from "../PreferenceSwitch.svelte";

  const profile = $derived(tabs.profile());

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

{#if !profile || profile.kind === "incognito"}<p class="ai-note">{m.work_regular_profile()}</p>
{:else}
  <SettingsGroup title={m.ask2_settings_group()}>
    <div class="notice-slot">
      {#if confirmingEmail}<div class="notice-card">
          <AutoSendConfirm onconfirm={confirmEmail} oncancel={cancelEmail} />
        </div>{/if}
    </div>
    <PreferenceSelect id="assist.permission_mode" preference="assist.permission_mode" />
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
    <AutoSendAccounts disabled={preferences.value("assist.auto_send_email") !== "true"} />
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
  </SettingsGroup>
{/if}

<style>
  .ai-note {
    margin: 0 16px;
    font-size: var(--text-label);
    line-height: 1.5;
    color: var(--color-muted);
  }

  /* The sandbox description has a second line for the Python state. */
  :global([data-setting="assist.sandbox_python"] .ui-settings-copy p) {
    white-space: pre-line;
  }

  /* Zero height: the confirmation floats over the group's rows and never
     pushes them (notices over the list, docs/fork-ui-rules.md). */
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
