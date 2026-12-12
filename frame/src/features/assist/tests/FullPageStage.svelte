<script lang="ts">
  import "$styles/global.css";
  import "$styles/browser.css";
  import { loadToolSlot } from "$features/tools";
  import AssistPage from "../components/AssistPage.svelte";

  // T-793: Ask Zephium where the app shows it, as the side panel (the tool slot,
  // with its shared draft) or as its own full page; the test moves it between them.
  let {
    where,
    profile,
    width = 1100,
    height = 760,
  }: {
    where: "panel" | "page" | "none";
    profile: string;
    width?: number;
    height?: number;
  } = $props();
</script>

<div class="stage" style:inline-size="{width}px" style:block-size="{height}px">
  {#if where === "panel"}
    <aside class="browser-sidebar panel">
      {#await loadToolSlot() then module}{@const Slot = module.default}<Slot
          tool="ai"
          {profile}
          onclose={() => {}}
        />{/await}
    </aside>
  {:else if where === "page"}
    <main class="internal-stage page"><AssistPage /></main>
  {/if}
</div>

<style>
  .stage {
    display: flex;
    box-sizing: border-box;
    background: var(--color-chrome);
  }

  .panel {
    display: flex;
    flex-direction: column;
    inline-size: 372px;
    background: var(--color-surface);
  }

  .page {
    display: flex;
    flex-direction: column;
    flex: 1;
  }
</style>
