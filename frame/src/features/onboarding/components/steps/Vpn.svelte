<script lang="ts">
  import { Cancel01Icon, Shield01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { VPN_EXTENSIONS, type VpnExtensionId } from "$domain/extensions";
  import Icon from "$shared/ui/Icon";
  import { choose, chosen } from "../../lib/vpn.svelte";

  const places: readonly { id: VpnExtensionId | null; name: string | null }[] = [
    ...VPN_EXTENSIONS,
    { id: null, name: null },
  ];
  let buttons = $state<HTMLButtonElement[]>([]);
  let current = $derived(chosen());

  function move(event: KeyboardEvent, index: number) {
    const step =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? 1
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? -1
          : 0;
    if (step === 0) return;
    event.preventDefault();
    const next = (index + step + places.length) % places.length;
    choose(places[next]?.id ?? null);
    buttons[next]?.focus();
  }
</script>

<div class="vpn">
  <div class="providers" role="radiogroup" aria-label={m.onb_vpn_title()}>
    {#each places as { id, name: label }, index (id ?? "none")}
      {@const on = current === id}
      {@const name = label ?? m.onb_vpn_none()}
      <button
        bind:this={buttons[index]}
        type="button"
        class="provider"
        role="radio"
        aria-checked={on}
        tabindex={on || (current === null && id === null) ? 0 : -1}
        style:--i={index}
        onclick={() => choose(id)}
        onkeydown={(event) => move(event, index)}
      >
        <span class="plate">
          {#if id === null}
            <Icon icon={Cancel01Icon} size={22} />
          {:else}
            <Icon icon={Shield01Icon} size={24} />
          {/if}
        </span>
        <span class="name">{name}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .vpn {
    display: grid;
    justify-items: start;
    gap: 22px;
  }

  .providers {
    display: grid;
    grid-template-columns: repeat(4, 76px);
    gap: 26px 14px;
  }

  .provider {
    display: grid;
    justify-items: center;
    gap: 8px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-faint);
    font: inherit;
    font-size: 11.5px;
    font-weight: 500;
    cursor: default;
    animation: lift 620ms var(--ease-emphasized) backwards;
    animation-delay: calc(240ms + var(--i) * 28ms);
  }

  .plate {
    display: grid;
    place-items: center;
    inline-size: 64px;
    block-size: 64px;
    border-radius: var(--radius-card);
    background: var(--color-surface);
    box-shadow: var(--shadow-raise);
    transition:
      box-shadow var(--motion-fast) var(--ease-out),
      scale var(--motion-slow) var(--ease-spring);
  }

  .provider:hover .plate {
    background-image: linear-gradient(var(--color-fill-hover), var(--color-fill-hover));
  }

  .provider:active .plate {
    scale: 0.93;
  }

  .provider:focus-visible {
    outline: none;
  }

  .provider:focus-visible .plate {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  .provider[aria-checked="true"] {
    color: var(--color-text);
  }

  .provider[aria-checked="true"] .plate {
    background-image: linear-gradient(var(--color-fill-active), var(--color-fill-active));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--color-lit) 75%, transparent);
  }

  .name {
    max-inline-size: 76px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @keyframes lift {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .provider {
      animation: none;
    }

    .plate {
      transition: none;
    }
  }
</style>
