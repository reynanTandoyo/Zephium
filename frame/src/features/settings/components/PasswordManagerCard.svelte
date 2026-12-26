<script lang="ts">
  import type { WebExtensionView } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Switch from "$shared/ui/Switch";
  import * as m from "$shared/i18n/messages";

  let {
    view,
    name,
    armed,
    onuse,
    onremove,
    onoptions,
  }: {
    view: WebExtensionView;
    name: string;
    armed?: boolean;
    onuse: (enabled: boolean) => void;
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

  let initial = $derived(name.trim().slice(0, 1).toUpperCase() || "?");
</script>

<article
  class="pm-card"
  data-disabled={!view.enabled || undefined}
  data-options={onoptions ? "" : undefined}
>
  <div class="pm-center">
    <div class="pm-logo" data-disabled={!view.enabled || undefined}>
      {#if view.icon}
        <img class="pm-logo-img" src={view.icon} alt="" />
      {:else}
        <span class="pm-logo-tile" aria-hidden="true">{initial}</span>
      {/if}
    </div>
    <span class="pm-name" title={name}>{name}</span>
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

  .pm-center {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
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

  /* A long name takes up to three lines inside the card (T-1252). */
  .pm-name {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 500;
    line-height: 1.3;
    text-align: center;
    text-overflow: ellipsis;
    overflow-wrap: anywhere;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    -webkit-box-orient: vertical;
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
