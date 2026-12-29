<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import { defaultBrowser } from "$domain/default-browser";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import { Tick02Icon } from "@hugeicons/core-free-icons";

  let status = $derived(defaultBrowser.current());
</script>

<!-- Every row keeps one shape whatever the answer: the choice is a box of one
     fixed size, so a row never grows or shrinks when the answer changes. -->
{#snippet choice(isDefault: boolean | null | undefined)}
  <div class="choice">
    {#if isDefault}
      <span class="done"
        ><Icon icon={Tick02Icon} size={14} />{m.general_default_apps_is_default()}</span
      >
    {:else}
      <Button
        size="compact"
        disabled={defaultBrowser.pending()}
        onclick={() => void defaultBrowser.request()}>{m.general_default_action()}</Button
      >
    {/if}
  </div>
{/snippet}

<SettingsGroup title={m.general_default_apps_title()} description={m.general_default_apps_hint()}>
  <SettingsRow settingId="general.default" title={m.general_default_apps_browsing()}>
    {@render choice(status?.is_default)}
  </SettingsRow>
  {#if preferences.enabled("mail")}
    <SettingsRow title={m.general_default_apps_email()}>
      {@render choice(status?.mail_default)}
    </SettingsRow>
  {/if}
  {#if preferences.enabled("calendar")}
    <SettingsRow title={m.general_default_apps_calendar()}>
      {@render choice(status?.calendar_default)}
    </SettingsRow>
  {/if}
</SettingsGroup>

<style>
  .choice {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    min-inline-size: 140px;
    block-size: var(--control-height);
  }

  .done {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-label);
    color: var(--color-text);
  }
</style>
