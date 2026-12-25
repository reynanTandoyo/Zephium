<script lang="ts" module>
  // Rows past the first screenful share the last beat anyway; leaving them
  // out of the entrance keeps launch from animating hundreds of layers.
  const CASCADE_ROWS = 15;
</script>

<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { Cancel01Icon, StopIcon } from "@hugeicons/core-free-icons";
  import { tabFallbackIcon } from "../lib/tab-icon";
  import { tabAsleep } from "../lib/tab-asleep";
  import type { TabView } from "$shared/ipc/bindings";
  import FavIcon from "$shared/ui/FavIcon";
  import { favicons } from "$domain/favicons";
  import { mcpAgentTabs } from "$domain/mcp-server";
  import Icon from "$shared/ui/Icon";
  import CaptureControl from "$shared/ui/CaptureControl";
  import AudioControl from "$shared/ui/AudioControl";
  import { tabs } from "$domain/tabs";
  import { closeOnMiddleClick } from "../lib/middle-click";
  import { MARQUEE_GAP_PX, planMarquee, type MarqueePlan } from "../lib/marquee";

  let {
    cascade = 0,
    tab,
    active,
    grouped = false,
    selected = false,
    multiSelecting = false,
    depth = 0,
    closable = true,
    class: className = "",
    splitCandidate,
    onSelect,
    onClose,
    onContextMenu,
    onPointerDown,
    onPointerMove,
    onPointerUp,
    onPointerCancel,
  }: {
    /** This row's place in the launch cascade. */
    cascade?: number;
    tab: TabView;
    active: boolean;
    grouped?: boolean;
    selected?: boolean;
    multiSelecting?: boolean;
    depth?: number;
    closable?: boolean;
    class?: string;
    splitCandidate: boolean;
    onSelect: (id: string, event: MouseEvent) => void;
    onClose: (id: string) => void;
    onContextMenu: (event: MouseEvent, tab: TabView) => void;
    onPointerDown: (event: PointerEvent, tab: TabView) => void;
    onPointerMove: (event: PointerEvent) => void;
    onPointerUp: (event: PointerEvent) => void;
    onPointerCancel: (event: PointerEvent) => void;
  } = $props();

  function closeTab(event: MouseEvent) {
    event.stopPropagation();
    onClose(tab.id);
  }

  // A tab with no page yet is a different thing from a page whose site simply
  // supplies no icon, and the row should say which.
  let fallback = $derived(tabFallbackIcon(tab.content, tab.url));
  // A page the engine has let go of or frozen. The current tab is never drawn
  // this way: it is the one in front, so whatever else is said of it, it is
  // not asleep.
  let asleep = $derived(tabAsleep(tab, active));
  // The AI app working in this tab, if any.
  let agentApp = $derived(mcpAgentTabs.appFor(tab.id));
  $effect(() => {
    void mcpAgentTabs.start();
  });
  let indent = $derived(grouped ? 8 : 8 + Math.min(depth, 8) * 13);

  let labelEl = $state<HTMLSpanElement | null>(null);
  let trackEl = $state<HTMLSpanElement | null>(null);
  let hovered = $state(false);
  let focused = $state(false);
  let reducedMotion = $state(false);
  let marqueePlan = $state<MarqueePlan | null>(null);
  let marqueeActive = $derived(marqueePlan?.active === true);
  // Fork (T-966): a split pane is too narrow for a title that runs by itself; it scrolls only while pointed at or focused.
  let engaged = $derived((active && !grouped) || hovered || focused);

  $effect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    reducedMotion = media.matches;
    const onChange = (event: MediaQueryListEvent) => {
      reducedMotion = event.matches;
    };
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  });

  $effect(() => {
    const title = tab.title;
    if (!engaged || reducedMotion || !labelEl || !title) {
      marqueePlan = null;
      return;
    }
    const label = labelEl;

    const measure = () => {
      const boxWidth = label.clientWidth;
      const textWidth = label.scrollWidth;
      const rtl = getComputedStyle(label).direction === "rtl";
      const plan = planMarquee({
        textWidth,
        boxWidth,
        gapPx: MARQUEE_GAP_PX,
        rtl,
        active: true,
        reducedMotion: false,
      });
      marqueePlan = plan.active ? plan : null;
    };

    measure();
    const observer = typeof ResizeObserver === "function" ? new ResizeObserver(measure) : null;
    observer?.observe(label);

    return () => {
      observer?.disconnect();
      marqueePlan = null;
    };
  });

  $effect(() => {
    const plan = marqueePlan;
    const track = trackEl;
    if (!plan || !plan.active || !track || typeof track.animate !== "function") return;
    const animation = track.animate(
      [
        { transform: "translate3d(0, 0, 0)", offset: 0 },
        { transform: "translate3d(0, 0, 0)", offset: plan.pauseFraction },
        { transform: `translate3d(${plan.signedDistancePx}px, 0, 0)`, offset: 1 },
      ],
      {
        duration: plan.cycleMs,
        iterations: Infinity,
        easing: "linear",
      },
    );
    return () => {
      animation.cancel();
    };
  });
</script>

<li
  data-motion-key={`tab:${tab.id}`}
  data-plate
  data-zephium-tab-id={tab.id}
  data-zephium-tab-url={tab.url ?? ""}
  data-zephium-projection-revision={tab.projection_revision}
  data-audio-host
  data-agent={agentApp !== null || undefined}
  class={["browse-tab", grouped && "browse-tab-grouped", className]}
  data-selected={active}
  data-asleep={asleep || undefined}
  data-multi-selected={selected || undefined}
  data-split-candidate={splitCandidate}
  data-cascade={cascade < CASCADE_ROWS || undefined}
  style:--cascade={cascade}
  onpointerenter={() => (hovered = true)}
  onpointerleave={() => (hovered = false)}
  onfocusin={() => (focused = true)}
  onfocusout={(event) => {
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
      focused = false;
    }
  }}
>
  <button
    type="button"
    class="tab-open"
    style:padding-inline-start={`${indent}px`}
    aria-current={active ? "page" : undefined}
    aria-pressed={multiSelecting ? selected : undefined}
    aria-label={tab.title || m.untitled_tab()}
    oncontextmenu={(event) => onContextMenu(event, tab)}
    onpointerdown={(event) => onPointerDown(event, tab)}
    onpointermove={onPointerMove}
    onpointerup={onPointerUp}
    onpointercancel={onPointerCancel}
    onclick={(event) => onSelect(tab.id, event)}
    {...closable ? closeOnMiddleClick(() => onClose(tab.id)) : {}}
  >
    <FavIcon
      image={favicons.image(tab.icon)}
      tone={favicons.tone(tab.icon)}
      loading={tab.loading}
      size={16}
      lit={active}
      {fallback}
      notched={!!tab.audio}
    />
    <span
      class="tab-label-host"
      data-marquee={marqueeActive || undefined}
      style:--marquee-gap={`${MARQUEE_GAP_PX}px`}
    >
      <span data-zephium-tab-label class="tab-label" bind:this={labelEl}>{tab.title}</span>
      {#if marqueeActive}
        <span class="tab-label-track" bind:this={trackEl} aria-hidden="true">
          <span class="tab-label-text">{tab.title}</span>
          <span class="tab-label-text">{tab.title}</span>
        </span>
      {/if}
    </span>
  </button>
  {#if tab.audio}
    <AudioControl
      audio={tab.audio}
      size={16}
      offset={indent}
      onToggle={(muted) => void tabs.setMuted(tab.id, muted)}
    />
  {/if}
  {#if tab.capture}
    <span class="tab-status" style:margin-inline-end={closable ? "28px" : "4px"}>
      <CaptureControl
        site={tab.url ?? tab.title}
        capture={tab.capture}
        onOpen={(x, y) => tabs.openMediaMenu(tab.id, x, y)}
      />
    </span>
  {/if}
  {#if agentApp !== null}
    <span
      class="tab-agent"
      data-closable={closable || undefined}
      data-capture={!!tab.capture || undefined}
      title={m.mcp_agent_tab_badge({ app: agentApp })}
    >
      <span class="tab-agent-dot" role="img" aria-label={m.mcp_agent_tab_badge({ app: agentApp })}
      ></span>
      <button
        type="button"
        class="tab-agent-stop"
        aria-label={m.mcp_agent_tab_stop()}
        onclick={(event) => {
          event.stopPropagation();
          void mcpAgentTabs.stop(tab.id);
        }}
        onpointerdown={(event) => event.stopPropagation()}
      >
        <Icon icon={StopIcon} size={11} />
      </button>
    </span>
  {/if}
  {#if closable}
    <button
      type="button"
      aria-label={m.close_named_tab({ title: tab.title || m.untitled_tab() })}
      title={m.close_tab()}
      class="tab-close"
      onclick={closeTab}
    >
      <Icon icon={Cancel01Icon} size={12} />
    </button>
  {/if}
</li>

<style>
  /*
    The close control is absolutely positioned rather than reserved in the
    layout. Reserving it cost 28px of every row permanently to a button that
    is invisible until hover, which at 240px is the difference between a
    readable title and one that dies mid-word.
  */
  .browse-tab {
    position: relative;
    display: flex;
    align-items: center;
    height: var(--row-sidebar);
    border-radius: var(--radius-row);
    color: var(--color-label-secondary);
    font-size: var(--sidebar-row-text);
    font-weight: var(--sidebar-row-weight);
    letter-spacing: -0.005em;
    transition:
      background-color var(--motion-fast) var(--ease-out),
      box-shadow var(--motion-fast) var(--ease-out),
      color var(--motion-base) var(--ease-out);
  }

  .browse-tab-grouped {
    border-radius: 0;
  }

  .browse-tab:not([data-selected="true"]):hover {
    background: var(--row-hover);
    color: var(--color-text);
  }

  /* Only the current tab is fully lit, and it is the one row genuinely above
     the column. The rest sit a step back so the list reads as one surface. */
  .browse-tab[data-selected="true"] {
    background: var(--row-active);
    color: var(--color-row-current, var(--color-text));
    font-weight: var(--sidebar-row-weight-current);
  }

  .browse-tab[data-selected="true"]:not(.browse-tab-grouped) {
    box-shadow: var(--row-rim);
  }

  .browse-tab[data-split-candidate="true"] {
    box-shadow: inset 0 0 0 1px var(--color-accent);
  }

  /* An asleep tab steps back: its mark dims and its title is muted, and nothing
     else changes (DEC-022). Hover brings the title colour back; the mark stays
     dim, so the row still says it holds no page. */
  .browse-tab[data-asleep="true"] {
    color: var(--color-muted);
  }

  .browse-tab[data-asleep="true"] :global(.favicon) {
    opacity: 0.55;
    transition: opacity var(--motion-base) var(--ease-out);
  }

  .browse-tab[data-multi-selected="true"],
  .browse-tab[data-multi-selected="true"]:hover {
    background: color-mix(in srgb, var(--color-accent) 16%, var(--row-active));
    box-shadow: inset 0 0 0 1px var(--color-accent);
    color: var(--color-text);
  }

  .browse-tab[data-multi-selected="true"][data-selected="true"] {
    box-shadow: inset 0 0 0 2px var(--color-accent);
  }

  .tab-open {
    display: flex;
    flex: 1;
    align-items: center;
    align-self: stretch;
    gap: 10px;
    min-width: 0;
    padding-inline-end: 4px;
    border: 0;
    border-radius: inherit;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: default;
  }

  /* The ring sits inside the row: outside it, it would collide with the
     rows above and below at a 4px gap. */
  .tab-open:focus-visible {
    outline-offset: -2px;
  }

  /*
    A title clipped with an ellipsis reads as a failure; the same title
    dissolving into the row's edge reads as a deliberate edge. The fade is
    always applied — on a short title the gradient falls past the last glyph,
    so it costs nothing and needs no overflow measurement.
  */
  .tab-label-host {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    mask-image: var(--mask-fade-end);
    mask-repeat: no-repeat;
    mask-position: left;
    mask-size: calc(100% - var(--label-reserve)) 100%;
    transition: --label-reserve var(--motion-fast) var(--ease-out);
  }

  .tab-label {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    mask-image: var(--mask-fade-end);
    mask-repeat: no-repeat;
    mask-position: left;
    mask-size: calc(100% - var(--label-reserve)) 100%;
    transition: --label-reserve var(--motion-fast) var(--ease-out);
  }

  .tab-label-host:dir(rtl),
  .tab-label:dir(rtl) {
    mask-image: var(--mask-fade-end-rtl);
    mask-position: right;
  }

  .tab-label-host[data-marquee="true"] .tab-label {
    color: transparent;
  }

  .tab-label-track {
    position: absolute;
    inset-block: 0;
    inset-inline-start: 0;
    display: inline-flex;
    align-items: center;
    gap: var(--marquee-gap, 32px);
    white-space: nowrap;
    pointer-events: none;
  }

  .tab-label-text {
    flex: none;
    white-space: nowrap;
  }

  /* The label keeps its width (DEC-022): room for the close control is made by
     shrinking the mask that fades the title's end, not by shrinking the box. */
  @property --label-reserve {
    syntax: "<length>";
    inherits: true;
    initial-value: 0;
  }

  /* While the close control shows, the title dissolves before it rather than
     running underneath it. */
  .browse-tab:is(:hover, :focus-within) .tab-label-host,
  :global([data-close-buttons="always"]) .browse-tab:has(.tab-close) .tab-label-host {
    --label-reserve: 22px;
  }

  .browse-tab[data-agent][data-agent] .tab-label-host {
    --label-reserve: 26px;
  }

  .browse-tab[data-agent][data-agent]:has(.tab-close) .tab-label-host {
    --label-reserve: 50px;
  }

  /* The badge lies over the title's faded end, like the close control, so the
     title keeps its box (DEC-022). */
  .tab-agent {
    position: absolute;
    inset-inline-end: 5px;
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .tab-agent[data-closable] {
    inset-inline-end: 28px;
  }

  .tab-agent[data-capture] {
    inset-inline-end: 56px;
  }

  .tab-agent-dot {
    width: 6px;
    height: 6px;
    border-radius: var(--radius-capsule);
    background: var(--color-accent);
  }

  .tab-agent-stop {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-inset);
    background: transparent;
    color: var(--color-accent);
    cursor: default;
  }

  .tab-agent-stop:hover {
    background: var(--row-pressed);
    color: var(--color-text);
  }

  .tab-status {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
  }

  .tab-close {
    position: absolute;
    inset-inline-end: 5px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 21px;
    height: 21px;
    border: 0;
    border-radius: var(--radius-inset);
    background: transparent;
    color: var(--color-faint);
    opacity: 0;
    cursor: default;
    transition:
      opacity var(--motion-fast) var(--ease-out),
      background-color var(--motion-fast) var(--ease-out),
      color var(--motion-fast) var(--ease-out);
  }

  .tab-close:hover {
    background: var(--row-pressed);
    color: var(--color-text);
  }

  :global([data-close-buttons="always"]) .tab-close,
  .tab-close:focus-visible {
    opacity: 1;
  }

  .browse-tab:hover .tab-close {
    opacity: 1;
  }

  @media (prefers-reduced-motion: reduce) {
    .browse-tab[data-asleep="true"] :global(.favicon) {
      transition: none;
    }
  }

  /* The system keeps its own text colours, so the muted title is carried by
     the disabled-text colour; the mark's opacity still applies. */
  @media (forced-colors: active) {
    .browse-tab[data-asleep="true"] {
      color: GrayText;
    }

    .browse-tab[data-multi-selected="true"] {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }

    .tab-agent-dot {
      background: CanvasText;
    }

    .tab-label {
      mask-image: none;
    }
  }
</style>
