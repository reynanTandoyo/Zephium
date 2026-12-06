<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { Camera01Icon, Mic01Icon } from "@hugeicons/core-free-icons";
  import { tabs } from "$domain/tabs";
  import Icon from "$shared/ui/Icon";
  import { tooltip } from "$shared/ui/Tooltip";

  // The tab holding a live call, wherever it sits: an Essential, a Today tab
  // or a pinned page. The one in front wins when several are on a call.
  let call = $derived.by(() => {
    const live = tabs
      .tabs()
      .filter(
        (tab) =>
          tab.capture && (tab.capture.camera !== "none" || tab.capture.microphone !== "none"),
      );
    return live.find((tab) => tab.id === tabs.activeId()) ?? live[0] ?? null;
  });
  let label = $derived(call ? m.call_return({ title: call.title || m.untitled_tab() }) : "");
  let video = $derived(call?.capture?.camera !== undefined && call.capture.camera !== "none");
  let recording = $derived(
    call?.capture?.camera === "active" || call?.capture?.microphone === "active",
  );
</script>

<!--
  A zero-height layer over the foot of the column, like the notice layer: the
  button is laid over the end of the tab list, so a call starting or ending
  moves nothing (DEC-022, T-611). Not part of Browse, where the tile or the
  tab row already carries the call; Mail, Calendar and Work hide those.
-->
<div class="call-layer" data-call-layer>
  {#if call}
    <button
      type="button"
      class="call-return"
      data-live={recording || undefined}
      data-tab-id={call.id}
      use:tooltip={{ label }}
      aria-label={label}
      onclick={() => tabs.activate(call!.id)}
    >
      <Icon icon={video ? Camera01Icon : Mic01Icon} size={16} />
    </button>
  {/if}
</div>

<style>
  .call-layer {
    position: relative;
    z-index: 40;
    flex: none;
    block-size: 0;
  }

  .call-return {
    position: absolute;
    inset-block-end: 4px;
    inset-inline: 0;
    display: grid;
    place-items: center;
    inline-size: 36px;
    block-size: 36px;
    margin-inline: auto;
    padding: 0;
    border: 0;
    border-radius: var(--radius-capsule);
    background: var(--color-tile);
    box-shadow: var(--shine), var(--shadow-tile);
    color: var(--color-muted);
    cursor: default;
    transition:
      background-color var(--motion-fast) var(--ease-out),
      scale var(--motion-base) var(--ease-spring);
  }

  .call-return[data-live] {
    background: var(--color-danger);
    color: var(--color-float);
  }

  .call-return:hover {
    background: var(--color-tile-hover);
  }

  .call-return[data-live]:hover {
    background: color-mix(in srgb, var(--color-danger) 85%, var(--color-text));
  }

  .call-return:active {
    scale: 0.94;
    transition-duration: var(--motion-instant);
  }

  .call-return:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }

  @media (forced-colors: active) {
    .call-return {
      border: 1px solid ButtonText;
      background: ButtonFace;
      color: ButtonText;
    }
  }
</style>
