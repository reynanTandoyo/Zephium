<script lang="ts">
  import PinIcon from "@hugeicons/core-free-icons/PinIcon";
  import type { WebExtensionView } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import IconButton from "$shared/ui/IconButton";
  import Switch from "$shared/ui/Switch";
  import * as m from "$shared/i18n/messages";

  let {
    view,
    name,
    canPin,
    pinReason,
    armed,
    onuse,
    onpin,
    onremove,
    onoptions,
  }: {
    view: WebExtensionView;
    name: string;
    canPin: boolean;
    pinReason: string;
    armed?: boolean;
    onuse: (enabled: boolean) => void;
    onpin: (pinned: boolean) => void;
    onremove: () => void;
    onoptions?: () => void;
  } = $props();

  let localArmed = $state(false);
  let isArmed = $derived(armed ?? localArmed);

  $effect(() => {
    if (armed !== undefined || !localArmed) return;
    const timer = setTimeout(() => {
      localArmed = false;
    }, 3000);
    return () => clearTimeout(timer);
  });

  function handleRemove() {
    if (armed !== undefined) {
      onremove();
      return;
    }
    if (!localArmed) {
      localArmed = true;
      return;
    }
    localArmed = false;
    onremove();
  }

  let pinDisabled = $derived(!view.enabled || (!view.pinned && !canPin));
  let showPinReason = $derived(!canPin && !view.pinned && pinReason.length > 0);
  let initial = $derived(name.trim().slice(0, 1).toUpperCase() || "?");
</script>

<article
  class="pm-card"
  data-disabled={!view.enabled || undefined}
  data-options={onoptions ? "" : undefined}
>
  <div class="pm-top">
    <IconButton
      icon={PinIcon}
      size={14}
      buttonSize={26}
      label={m.settings_passwords_pin_label({ name })}
      active={view.pinned}
      disabled={pinDisabled}
      onclick={() => onpin(!view.pinned)}
    />
  </div>

  <div class="pm-center">
    <div class="pm-logo" data-disabled={!view.enabled || undefined}>
      {#if view.icon}
        <img class="pm-logo-img" src={view.icon} alt="" />
      {:else}
        <span class="pm-logo-tile" aria-hidden="true">{initial}</span>
      {/if}
    </div>
    <span class="pm-name" title={name}>{name}</span>
    <span class="pm-caption" title={showPinReason ? pinReason : undefined}>
      {#if showPinReason}{pinReason}{/if}
    </span>
  </div>

  <div class="pm-footer">
    <Button
      size="compact"
      variant={isArmed ? "danger" : "ghost"}
      aria-label={isArmed ? m.webext_store_remove_again({ name }) : m.action_remove()}
      onclick={handleRemove}
    >
      {m.action_remove()}
    </Button>
    <Switch
      label={m.settings_passwords_use({ name })}
      labelHidden
      checked={view.enabled}
      onchange={(next) => onuse(next)}
    />
  </div>
</article>

<style>
  .pm-card {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    width: 168px;
    height: 184px;
    padding: 10px 12px 12px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-surface);
  }

  .pm-top {
    display: flex;
    justify-content: flex-end;
    min-height: 26px;
  }

  .pm-center {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .pm-logo {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: var(--radius-control);
    transition:
      opacity var(--motion-fast) var(--ease-out),
      filter var(--motion-fast) var(--ease-out);
  }

  .pm-logo[data-disabled="true"] {
    opacity: 0.4;
    filter: grayscale(1);
  }

  .pm-logo-img {
    width: 44px;
    height: 44px;
    object-fit: contain;
    border-radius: var(--radius-control);
  }

  .pm-logo-tile {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-control);
    background: var(--color-fill);
    color: var(--color-text);
    font-size: var(--text-title);
    font-weight: 600;
  }

  .pm-name {
    max-width: 100%;
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 500;
    line-height: 1.3;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pm-caption {
    max-width: 100%;
    height: 16px;
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-caption);
    line-height: 16px;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pm-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-width: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .pm-logo {
      transition: none;
    }
  }
</style>
