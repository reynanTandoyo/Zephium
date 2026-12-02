<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { preferences } from "$domain/preferences";
  import { fonts } from "$domain/appearance";

  const SYSTEM =
    '-apple-system, BlinkMacSystemFont, system-ui, "Segoe UI Variable Text", "Segoe UI", sans-serif';
  // Each face is named and shown in itself; the names are the fonts' own.
  const faces: readonly { value: fonts.InterfaceFont; name: () => string; family: string }[] = [
    { value: "system", name: m.look_font_system, family: SYSTEM },
    { value: "inter", name: () => "Inter", family: `"Zephium Inter", ${SYSTEM}` },
    {
      value: "source-sans",
      name: () => "Source Sans 3",
      family: `"Zephium Source Sans 3", ${SYSTEM}`,
    },
    {
      value: "ibm-plex-sans",
      name: () => "IBM Plex Sans",
      family: `"Zephium IBM Plex Sans", ${SYSTEM}`,
    },
    {
      value: "atkinson",
      name: () => "Atkinson Hyperlegible Next",
      family: `"Zephium Atkinson Hyperlegible Next", ${SYSTEM}`,
    },
    { value: "nunito", name: () => "Nunito", family: `"Zephium Nunito", ${SYSTEM}` },
    {
      value: "source-serif",
      name: () => "Source Serif 4",
      family: `"Zephium Source Serif 4", ui-serif, "Sitka Text", Georgia, serif`,
    },
    { value: "lexend", name: () => "Lexend", family: `"Zephium Lexend", ${SYSTEM}` },
    {
      value: "jetbrains-mono",
      name: () => "JetBrains Mono",
      family: `"Zephium JetBrains Mono", ui-monospace, "Cascadia Mono", Consolas, monospace`,
    },
  ];
  let group: HTMLDivElement;
  // A stored id from an earlier release is shown as the face it became.
  let current = $derived(fonts.canonicalFont(preferences.value("ui.font")));

  // The samples are set in their own faces, so this page asks for each face's
  // Latin file (tens of KB each) as it opens. Nothing else does.
  onMount(() => {
    for (const { value } of faces) void fonts.loadFont(value);
  });

  function key(event: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    const rtl = getComputedStyle(group).direction === "rtl" && event.key.startsWith("Arrow");
    const index = faces.findIndex((face) => face.value === current);
    const next = faces[(index + (rtl ? -step : step) + faces.length) % faces.length]!;
    void preferences.set("ui.font", next.value);
    group.querySelector<HTMLElement>(`[data-face="${next.value}"]`)?.focus();
  }
</script>

<div class="head" data-setting="appearance.font">
  <h3>{m.look_font()}</h3>
  <p>{m.look_font_desc()}</p>
</div>
<div
  class="faces"
  role="radiogroup"
  aria-label={m.look_font()}
  tabindex="-1"
  bind:this={group}
  onkeydown={key}
>
  {#each faces as face (face.value)}
    {@const chosen = current === face.value}
    <button
      type="button"
      role="radio"
      class="face"
      aria-checked={chosen}
      tabindex={chosen ? 0 : -1}
      data-face={face.value}
      title={face.name()}
      disabled={preferences.saving() && !chosen}
      onclick={() => void preferences.set("ui.font", face.value)}
    >
      <span class="sample" style:font-family={face.family} aria-hidden="true">Aa</span>
      <span class="name" style:font-family={face.family}>{face.name()}</span>
    </button>
  {/each}
</div>

<style>
  /* The row's own copy, set as a settings row sets it, with the choice
     under it rather than beside it. */
  .head {
    padding: 14px 18px 12px;
  }

  h3 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 500;
    line-height: 19px;
    letter-spacing: -0.008em;
  }

  p {
    margin: 2px 0 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  /* Three columns of fixed-height tiles: the grid has the same rectangles at
     every interface size and in every language. */
  .faces {
    position: relative;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
    padding: 0 18px 18px;
    outline: none;
  }

  /* The hairline a settings row would draw above the next one. */
  .faces::after {
    content: "";
    position: absolute;
    inset-inline: 16px 0;
    bottom: 0;
    height: 1px;
    background: var(--color-border);
  }

  .face {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    height: 74px;
    min-width: 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius-row);
    background: var(--color-fill);
    color: var(--color-label-secondary);
    font: inherit;
    cursor: default;
    transition:
      background-color var(--motion-instant) var(--ease-smooth),
      box-shadow var(--motion-fast) var(--ease-out),
      scale var(--motion-slow) var(--ease-spring);
  }

  .face:hover {
    background: var(--color-fill-hover);
  }

  .face:active {
    scale: 0.97;
  }

  .face:focus-visible {
    outline: none;
    box-shadow:
      0 0 0 2px var(--color-surface),
      0 0 0 3.5px var(--color-ring);
  }

  /* The chosen face lifts the way a segment's thumb does, rather than
     taking a ring. */
  .face[aria-checked="true"] {
    background: var(--row-active);
    box-shadow: var(--shine-top);
    color: var(--color-text);
  }

  .sample {
    color: var(--color-text);
    font-size: 24px;
    line-height: 30px;
    letter-spacing: -0.01em;
  }

  /* One line at every size; a long name ends in an ellipsis rather than
     growing the tile. */
  .name {
    box-sizing: border-box;
    max-inline-size: 100%;
    padding-inline: 8px;
    overflow: hidden;
    font-size: var(--text-label);
    line-height: 20px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .face[aria-checked="true"] .name {
    font-weight: 600;
  }

  @media (forced-colors: active) {
    .face[aria-checked="true"] {
      outline: 2px solid Highlight;
    }
  }
</style>
