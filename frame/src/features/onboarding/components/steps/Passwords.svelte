<script lang="ts">
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { PASSWORD_MANAGERS, type PasswordManagerId } from "$domain/extensions";
  import Icon from "$shared/ui/Icon";
  import { choose, chosen } from "../../lib/passwords.svelte";
  import iconBitwarden from "../../marks/passwords/bitwarden.png";
  import icon1Password from "../../marks/passwords/1password.png";
  import iconKeePassXC from "../../marks/passwords/keepassxc-browser.png";
  import iconKee from "../../marks/passwords/kee.png";
  import iconProton from "../../marks/passwords/proton-pass.png";
  import iconDashlane from "../../marks/passwords/dashlane.png";
  import iconLastPass from "../../marks/passwords/lastpass.png";
  import iconNordPass from "../../marks/passwords/nordpass.png";
  import iconKeeper from "../../marks/passwords/keeper.png";
  import iconEnpass from "../../marks/passwords/enpass.png";
  import iconRoboForm from "../../marks/passwords/roboform.png";

  const ICONS: Record<PasswordManagerId, string> = {
    nngceckbapebfimnlniiiahkandclblb: iconBitwarden,
    aeblfdkhhhdcdjpifhhbdiojplfjncoa: icon1Password,
    oboonakemofpalcgghocfoadofidjkkk: iconKeePassXC,
    mmhlniccooihdimnnjhamobppdhaolme: iconKee,
    ghmbeldphafepmbegfdlkpapadhbakde: iconProton,
    fdjamakpfbbddfjaooikfcpapjohcfmg: iconDashlane,
    hdokiejnpimakedhajhdlcegeplioahd: iconLastPass,
    eiaeiblijfjekdanodkjadfinkhbfgcd: iconNordPass,
    bfogiafebfohielmmehodmfbbebbbpei: iconKeeper,
    kmcfomidfpdkfieipokbalgegidffkal: iconEnpass,
    pnlccmojcmeohlpggmfnbbiapkmbliob: iconRoboForm,
  };

  const KEEPASSXC: PasswordManagerId = "oboonakemofpalcgghocfoadofidjkkk";

  // The managers, then None, as one radio group of 12 places.
  const places: readonly { id: PasswordManagerId | null; name: string | null }[] = [
    ...PASSWORD_MANAGERS,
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

<div class="passwords">
  <div class="managers" role="radiogroup" aria-label={m.onb_passwords_title()}>
    {#each places as { id, name: label }, index (id ?? "none")}
      {@const on = current === id}
      {@const name = label ?? m.onb_passwords_none()}
      <button
        bind:this={buttons[index]}
        type="button"
        class="manager"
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
            <img src={ICONS[id]} alt="" width="34" height="34" draggable="false" />
          {/if}
        </span>
        <span class="name">{name}</span>
      </button>
    {/each}
  </div>

  <p class="note">{m.onb_passwords_after()} {m.onb_passwords_where()}</p>
  {#if current === KEEPASSXC}
    <p class="note" role="status">{m.onb_passwords_keepassxc_note()}</p>
  {/if}
</div>

<style>
  .passwords {
    display: grid;
    justify-items: start;
    gap: 22px;
  }

  .managers {
    display: grid;
    grid-template-columns: repeat(4, 76px);
    gap: 26px 14px;
  }

  .manager {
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

  /* A solid plate: the marks have transparent corners, and the scene shows
     through anything see-through. */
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

  .manager:hover .plate {
    background-image: linear-gradient(var(--color-fill-hover), var(--color-fill-hover));
  }

  .manager:active .plate {
    scale: 0.93;
  }

  .manager:focus-visible {
    outline: none;
  }

  .manager:focus-visible .plate {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  .manager[aria-checked="true"] {
    color: var(--color-text);
  }

  .manager[aria-checked="true"] .plate {
    background-image: linear-gradient(var(--color-fill-active), var(--color-fill-active));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--color-lit) 75%, transparent);
  }

  .name {
    max-inline-size: 76px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .note {
    max-inline-size: 36ch;
    margin: 0;
    color: var(--color-faint);
    font-size: 12.5px;
    line-height: 1.45;
  }

  @keyframes lift {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .manager {
      animation: none;
    }

    .plate {
      transition: none;
    }
  }
</style>
