<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { ArrowUpRight01Icon, Cancel01Icon, PinOffIcon } from "@hugeicons/core-free-icons";
  import { commands } from "$shared/ipc/bindings";
  import { layout } from "$domain/layout";
  import { webPanels, type PanelEntry } from "$domain/web-panels";
  import { favicons } from "$domain/favicons";
  import FavIcon from "$shared/ui/FavIcon";
  import IconButton from "$shared/ui/IconButton";
  import * as m from "$shared/i18n/messages";

  /**
   * Fork (T-957): a pinned site in the tool column. The page itself is native:
   * Rust lays it over the rect this slot measures, so the slot only reserves
   * the space and reports where it stands. Nothing here moves when the page
   * arrives; the head and the body keep their size either way.
   */
  let {
    url,
    profile,
    onclose,
    onunpin,
  }: { url: string; profile: string; onclose: () => void; onunpin: (url: string) => void } =
    $props();

  const entry = $derived<PanelEntry | undefined>(
    webPanels.list(profile).find((candidate) => candidate.url === url),
  );
  const shown = $derived(layout.webPanel());
  const title = $derived(shown?.title || entry?.title || new URL(url).host);
  const icon = $derived(favicons.forPage(url));
  let body = $state<HTMLElement>();
  let late = $state(false);
  let sent: webPanels.PanelRect | null = null;
  let asked = false;
  let frame = 0;

  const same = (a: webPanels.PanelRect | null, b: webPanels.PanelRect) =>
    !!a &&
    Math.abs(a.x - b.x) < 0.5 &&
    Math.abs(a.y - b.y) < 0.5 &&
    Math.abs(a.width - b.width) < 0.5 &&
    Math.abs(a.height - b.height) < 0.5;

  /** Reports where the slot stands: the first time as a request to show the page, then as its geometry. */
  function measure() {
    const element = body;
    if (!element) return;
    const box = element.getBoundingClientRect();
    if (box.width < 1 || box.height < 1) return;
    const rect = { x: box.left, y: box.top, width: box.width, height: box.height };
    if (!asked) {
      asked = true;
      sent = rect;
      webPanels.show(url, rect);
      return;
    }
    if (same(sent, rect)) return;
    // The first layout the page was shown under names its generation.
    const generation = untrack(() => layout.webPanel()?.generation);
    if (generation === undefined) return;
    sent = rect;
    webPanels.setRect(rect, generation);
  }

  function schedule() {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(measure);
  }

  // The column widens while the tool opens, so the slot is followed for the
  // length of that move as well as whenever it is resized afterwards.
  $effect(() => {
    const element = body;
    if (!element) return;
    const observer = new ResizeObserver(schedule);
    observer.observe(element);
    window.addEventListener("resize", schedule);
    let settling = 0;
    const settle = () => {
      measure();
      if (settling++ < 45) requestAnimationFrame(settle);
    };
    requestAnimationFrame(settle);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", schedule);
      cancelAnimationFrame(frame);
    };
  });

  // Another pinned site in the same column is asked for afresh.
  $effect(() => {
    void url;
    untrack(() => {
      asked = false;
      sent = null;
      schedule();
    });
  });

  // The projected generation arriving is the moment a waiting geometry can be sent.
  $effect(() => {
    void shown?.generation;
    untrack(schedule);
  });

  $effect(() => {
    void url;
    late = false;
    const timer = setTimeout(() => (late = true), 2000);
    return () => clearTimeout(timer);
  });

  onDestroy(() => {
    cancelAnimationFrame(frame);
    webPanels.hide();
  });

  function openAsTab() {
    void commands.browserOpenUrl(url, true).catch(() => {});
    onclose();
  }
</script>

<section class="web-panel" aria-label={title} data-presented={shown?.presented ? "true" : "false"}>
  <header class="web-panel-head">
    <span class="web-panel-mark"
      ><FavIcon image={icon?.image ?? null} tone={icon?.tone ?? "mid"} size={16} /></span
    >
    <h2 class="web-panel-title" {title}>{title}</h2>
    <IconButton icon={ArrowUpRight01Icon} label={m.web_panel_open_tab()} onclick={openAsTab} />
    <IconButton icon={PinOffIcon} label={m.web_panel_unpin()} onclick={() => onunpin(url)} />
    <IconButton icon={Cancel01Icon} label={m.web_panel_close()} onclick={onclose} />
  </header>
  <div class="web-panel-body" bind:this={body}>
    {#if !shown?.presented}<p class="web-panel-state" role="status">
        {late && !shown ? m.web_panel_unavailable() : m.glance_loading()}
      </p>{/if}
  </div>
</section>

<style>
  .web-panel {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    min-height: 0;
  }

  .web-panel-head {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    block-size: 44px;
    padding-inline: 12px 8px;
  }

  .web-panel-mark {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 20px;
  }

  .web-panel-title {
    flex: 1;
    min-inline-size: 0;
    margin: 0;
    overflow: hidden;
    color: var(--color-text);
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The native page stands over this body; what shows here is only what is
     under it until it has painted, at the size it will have. */
  .web-panel-body {
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 0;
    border-radius: var(--radius-inset);
    background: var(--color-surface, canvas);
  }

  .web-panel-state {
    margin: 0;
    color: var(--color-label-secondary);
    font-size: 13px;
    text-align: center;
  }
</style>
