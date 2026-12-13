<script lang="ts">
  import { tick } from "svelte";
  import { Tick02Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import ColourForm from "$shared/ui/ColourForm";
  import Icon from "$shared/ui/Icon";
  import { tooltip } from "$shared/ui/Tooltip";

  type Refusal = "invalid" | "duplicate" | "full" | "failed";

  let {
    colours,
    value,
    label,
    columns = 8,
    onpick,
    onadd,
  }: {
    colours: { hex: string; name: string }[];
    value: string;
    label: string;
    columns?: number;
    onpick: (hex: string) => void;
    /** Adds a named colour to the palette; without it there is no
     *  "Custom colour…" entry. */
    onadd?: (hex: string, name: string) => Promise<Refusal | null>;
  } = $props();

  let adding = $state(false);
  let group = $state<HTMLElement>();
  let addButton = $state<HTMLButtonElement>();
  let focused = $state<number | null>(null);

  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  // A colour from before the palette (an old account colour) stays choosable.
  const swatches = $derived(
    colours.some((entry) => same(entry.hex, value))
      ? colours
      : [{ hex: value, name: m.swatch_custom_current({ hex: value }) }, ...colours],
  );
  const current = $derived(
    Math.max(
      0,
      swatches.findIndex((entry) => same(entry.hex, value)),
    ),
  );
  // One tab stop for the whole grid; the arrow keys travel inside it.
  const stop = $derived(focused ?? current);

  function keydown(event: KeyboardEvent) {
    const step =
      event.key === "ArrowRight"
        ? 1
        : event.key === "ArrowLeft"
          ? -1
          : event.key === "ArrowDown"
            ? columns
            : event.key === "ArrowUp"
              ? -columns
              : 0;
    if (step === 0) return;
    const buttons = [...(group?.querySelectorAll<HTMLElement>("button[data-swatch]") ?? [])];
    const at = buttons.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const next = at + step;
    if (next < 0 || next >= buttons.length) return;
    event.preventDefault();
    focused = next;
    buttons[next]?.focus();
  }

  async function add(hex: string, name: string): Promise<Refusal | null> {
    if (!onadd) return "failed";
    const refusal = await onadd(hex, name);
    if (refusal === null) {
      adding = false;
      onpick(hex.toLowerCase());
      await tick();
      addButton?.focus();
    }
    return refusal;
  }
</script>

<div class="swatches">
  <!-- The group only listens for the arrow keys that its own buttons receive. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={group}
    class="grid"
    role="group"
    aria-label={label}
    style:--columns={columns}
    onkeydown={keydown}
  >
    {#each swatches as entry, index (entry.hex)}
      {@const pressed = same(entry.hex, value)}
      <button
        type="button"
        class="swatch"
        data-swatch
        data-dismiss
        aria-pressed={pressed}
        aria-label={entry.name}
        tabindex={index === stop ? 0 : -1}
        style:background={entry.hex}
        use:tooltip={{ label: entry.name }}
        onfocus={() => (focused = index)}
        onclick={() => onpick(entry.hex.toLowerCase())}
      >
        {#if pressed}<span class="tick"><Icon icon={Tick02Icon} size={14} /></span>{/if}
      </button>
    {/each}
  </div>
  {#if onadd}
    <div class="add">
      {#if adding}
        <ColourForm
          submitLabel={m.colours_form_add()}
          onsubmit={add}
          oncancel={() => {
            adding = false;
            void tick().then(() => addButton?.focus());
          }}
        />
      {:else}
        <Button bind:ref={addButton} variant="ghost" onclick={() => (adding = true)}>
          {m.swatch_custom_add()}
        </Button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .swatches {
    display: grid;
    gap: 8px;
    min-inline-size: 0;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(var(--columns), 22px);
    gap: 6px;
    justify-content: start;
  }

  .swatch {
    position: relative;
    display: grid;
    place-items: center;
    box-sizing: border-box;
    inline-size: 22px;
    block-size: 22px;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--color-text) 16%, transparent);
    cursor: default;
    transition: scale var(--motion-fast) var(--ease-snap);
  }

  .swatch:hover {
    scale: 1.1;
  }

  .swatch:active {
    scale: 0.92;
  }

  .swatch:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  /* A white tick with a dark outline reads on light and dark swatches alike. */
  .tick {
    display: grid;
    color: white;
    filter: drop-shadow(0 0 1px black) drop-shadow(0 0 1px black);
  }

  @media (prefers-reduced-motion: reduce) {
    .swatch {
      transition: none;
    }

    .swatch:hover,
    .swatch:active {
      scale: 1;
    }
  }

  @media (forced-colors: active) {
    .swatch {
      border: 1px solid ButtonText;
      forced-color-adjust: none;
    }
  }
</style>
