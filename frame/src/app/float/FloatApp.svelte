<!--
  The page of the float window (T-1114): a small native window that floats a
  card over the visible web page. Web pages are native views above the frame,
  so the main window cannot draw over one; this window can.

  Native names the card (the `zephium:float-card` event, and `floatCardState`
  once at load), this page draws it, measures it and answers with
  `floatCardLayout`; only that answer places and shows the window. The
  container is one constant box for each kind of card (DEC-022): a card
  arriving, changing or leaving changes what is inside it, never the box. Escape and the card's own close
  button ask native to close the card.
-->
<script lang="ts">
  import { onMount, type Component } from "svelte";
  import { commands, type FloatCardStateV1 } from "$shared/ipc/bindings";
  import { events } from "$shared/ipc/native-events";
  import { theme } from "$domain/appearance";
  import { loadPageQrCard } from "$features/address";
  import { loadApprovalCard } from "$features/mcp-approval";
  import * as m from "$shared/i18n/messages";
  import { applyLanguage } from "$shared/lib/locale.svelte";
  import RenderBoundary from "$shared/ui/RenderBoundary";

  type QrBody = Component<{ url: string; onclose: () => void }>;
  type ApprovalBody = Component<{ onclose: () => void }>;

  /** One lazy loader per kind of card the window can show. */
  const loaders = { qr: loadPageQrCard, approval: loadApprovalCard };

  /** A size within this many pixels of the last report is not a change. */
  const SIZE_TOLERANCE = 1;

  let shown = $state.raw<FloatCardStateV1>({ generation: 0, card: null });
  let bodies = $state.raw<{ qr?: QrBody; approval?: ApprovalBody }>({});
  let box = $state<HTMLElement | null>(null);
  let reported: { generation: number | null; width: number; height: number } = {
    generation: -1,
    width: 0,
    height: 0,
  };

  let kind = $derived(shown.card?.kind ?? null);
  let qrBody = $derived(bodies.qr ?? null);
  let approvalBody = $derived(bodies.approval ?? null);

  /** Asks native to close the card. `button` tells it the card's own close
   *  button asked, not the Escape key, so the diagnostics line names it. */
  function close(button = false) {
    void commands.floatCardClose(button).catch(() => {});
  }

  function onKeydown(event: KeyboardEvent) {
    // A card that has its own use for Escape (Deny) takes it first.
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    close(false);
  }

  /** Takes what native says now. An answer older than the one held is a late
   *  arrival about a card that has been replaced, so it is dropped. */
  function apply(next: FloatCardStateV1) {
    if ((next.generation ?? 0) < (shown.generation ?? 0)) return;
    shown = next;
  }

  /** Tells native the size of the card drawn for the current generation: once
   *  for each generation, then again only when the size really changed. */
  function report() {
    const element = box;
    const current = shown;
    if (!element || !current.card || !drawn()) return;
    const rect = element.getBoundingClientRect();
    const width = Math.ceil(rect.width);
    const height = Math.ceil(rect.height);
    if (width <= 0 || height <= 0) return;
    if (
      reported.generation === current.generation &&
      Math.abs(reported.width - width) < SIZE_TOLERANCE &&
      Math.abs(reported.height - height) < SIZE_TOLERANCE
    ) {
      return;
    }
    reported = { generation: current.generation, width, height };
    void commands.floatCardLayout(current.generation, width, height).catch(() => false);
  }

  /** Whether the card native names has its body loaded and on screen. */
  function drawn(): boolean {
    return kind !== null && bodies[kind] != null;
  }

  // Load the body of the kind that is wanted. A body that cannot load closes
  // the card: nothing half drawn may take the window's place.
  $effect(() => {
    const wanted = kind;
    if (wanted === null || bodies[wanted]) return;
    let current = true;
    const load: () => Promise<{ default: QrBody | ApprovalBody }> = loaders[wanted];
    load().then(
      (module) => {
        if (current) bodies = { ...bodies, [wanted]: module.default };
      },
      () => {
        if (current) close(false);
      },
    );
    return () => {
      current = false;
    };
  });

  // The first report of a card, and of the next card, even when the box keeps
  // its size: the observer below only sees size changes.
  $effect(() => {
    void shown;
    void qrBody;
    void approvalBody;
    report();
  });

  $effect(() => {
    const element = box;
    if (!element) return;
    const observer = new ResizeObserver(report);
    observer.observe(element);
    return () => observer.disconnect();
  });

  onMount(() => {
    let disposed = false;
    let stopCard: (() => void) | null = null;
    let stopUi: (() => void) | null = null;
    void (async () => {
      try {
        stopCard = await events.floatCard.listen(({ payload }) => apply(payload));
        stopUi = await events.uiCommand.listen(({ payload }) => {
          const look = theme.customizationKeys.find((key) =>
            payload.startsWith(`preference.${key}=`),
          );
          if (look) theme.customize(look, payload.slice(`preference.${look}=`.length));
          if (payload.startsWith("preference.ui.language="))
            void applyLanguage(payload.slice("preference.ui.language=".length));
        });
        await theme.init();
        const [language, ...look] = await Promise.all([
          commands.settingGet("ui.language").catch(() => null),
          ...theme.customizationKeys.map((key) => commands.settingGet(key).catch(() => null)),
        ]);
        theme.customizationKeys.forEach((key, index) => {
          const value = look[index];
          if (value != null) theme.customize(key, value);
        });
        await applyLanguage(language);
        const first = await commands.floatCardState();
        if (!disposed) apply(first);
      } catch {
        // Without a card the window stays hidden; native drops a card that
        // gets no size report.
      }
    })();
    return () => {
      disposed = true;
      stopCard?.();
      stopUi?.();
      theme.dispose();
    };
  });
</script>

<svelte:window onkeydown={onKeydown} />

<div class="float-card" data-kind={kind} bind:this={box}>
  <RenderBoundary title={m.surface_render_failed()} retryLabel={m.surface_retry()}>
    {#if shown.card?.kind === "qr" && qrBody}
      {@const Body = qrBody}
      <Body url={shown.card.url} onclose={() => close(true)} />
    {:else if kind === "approval" && approvalBody}
      {@const Body = approvalBody}
      <Body onclose={() => close(true)} />
    {/if}
  </RenderBoundary>
</div>

<style>
  /* The box never changes with the card inside it. Its width is fixed, so the
     card's height is the one thing measured and reported. */
  .float-card {
    box-sizing: border-box;
    inline-size: 280px;
    background: var(--color-surface);
    color: var(--color-text);
  }

  .float-card[data-kind="approval"] {
    inline-size: 420px;
  }
</style>
