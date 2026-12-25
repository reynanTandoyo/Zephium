<script lang="ts">
  import { untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import type { MediaDeviceKindView, SiteMediaDevicesView } from "$shared/ipc/bindings";
  import { mediaDevices, sitePermissions } from "$domain/permissions";
  import { kindsInUse } from "../lib/site-info";
  import Disclosure from "$shared/ui/Disclosure";

  /** Fork (T-787, T-795): which camera and microphone the site uses. It reads
   *  them each time `open` turns true, and never while closed; it draws
   *  nothing where the system, not Zephium, asks which device to use. The
   *  automatic choice is the built-in camera (DEC-083).
   *
   *  Each device is a name over a control as wide as the panel, and its list
   *  is the chrome's own menu (Disclosure, already loaded with the column):
   *  the shared Select would add its floating-UI chunk, some 127 kB, to this
   *  panel's. The list opens over the panel, inside its edges, so the panel
   *  neither grows nor scrolls when it does (DEC-022). */
  let {
    origin,
    open,
    capture = null,
  }: {
    origin: string;
    open: boolean;
    capture?: { camera: string; microphone: string } | null;
  } = $props();

  const AUTOMATIC = "";
  const KINDS: readonly MediaDeviceKindView[] = ["camera", "microphone"];
  const names: Record<MediaDeviceKindView, () => string> = {
    camera: m.pref_privacy_camera,
    microphone: m.pref_privacy_microphone,
  };
  /** Every note the slot under the controls can show: it keeps the room of
   *  the tallest, so none of them moves the panel. */
  const rooms = [m.site_device_failed, m.site_device_no_page, m.site_device_unlabelled];
  /** Between the control and its list, and between the list and the panel's edge. */
  const GAP = 4;

  type Option = { value: string; label: string; detail: string | null };

  let view = $state.raw<SiteMediaDevicesView | null>(null);
  /** The site has a decision for its camera or microphone. */
  let decided = $state(false);
  // Only a site that asked, uses one or has a device chosen needs the choice;
  // on every other page the rows were in the way (T-1226).
  const wanted = $derived(
    decided ||
      kindsInUse(capture).size > 0 ||
      (view?.camera ?? null) !== null ||
      (view?.microphone ?? null) !== null,
  );
  let busy = $state(false);
  let failed = $state(false);
  // What was just picked, shown until it is saved; a change that did not go
  // through puts the control back to what is.
  let choosing = $state.raw<Partial<Record<MediaDeviceKindView, string>>>({});
  let latest = 0;
  let rows = $state<Partial<Record<MediaDeviceKindView, HTMLElement>>>({});
  /** Where each list opens: under its control, or over it where the panel
   *  has more room above; and how tall it may be inside the panel. */
  let places = $state.raw<Partial<Record<MediaDeviceKindView, { up: boolean; room: number }>>>({});

  let devices = $derived(view?.devices ?? null);
  let note = $derived(
    failed
      ? m.site_device_failed()
      : devices === null
        ? m.site_device_no_page()
        : !devices.labelled
          ? m.site_device_unlabelled()
          : "",
  );

  function chosen(kind: MediaDeviceKindView): string | null {
    return (kind === "camera" ? view?.camera : view?.microphone) ?? null;
  }

  function optionsFor(kind: MediaDeviceKindView): Option[] {
    const listed = (kind === "camera" ? devices?.cameras : devices?.microphones) ?? [];
    const current = chosen(kind);
    // A chosen device that is not plugged in, or that this page cannot name
    // yet, stays on the list so the choice can be seen and undone.
    const labels = [...new Set(current === null ? listed : [...listed, current])];
    const automatic = kind === "camera" ? (devices?.automatic_camera ?? null) : null;
    const shown = mediaDevices.deviceNames(automatic === null ? labels : [...labels, automatic]);
    return [
      {
        value: AUTOMATIC,
        label: m.site_device_automatic(),
        detail: automatic === null ? null : (shown.get(automatic) ?? automatic),
      },
      ...labels.map((label) => ({ value: label, label: shown.get(label) ?? label, detail: null })),
    ];
  }

  /** The option shown on the control; Automatic where the value is not listed. */
  function currentOf(options: readonly Option[], value: string): Option {
    return (
      options.find((option) => option.value === value) ??
      options[0] ?? { value: AUTOMATIC, label: m.site_device_automatic(), detail: null }
    );
  }

  async function load() {
    const mine = ++latest;
    const [next, permissions] = await Promise.all([
      mediaDevices.get(origin),
      sitePermissions.list(origin),
    ]);
    if (mine !== latest) return;
    view = next;
    decided = (permissions?.entries ?? []).some(
      (entry) =>
        entry.origin === origin && (entry.kind === "camera" || entry.kind === "microphone"),
    );
  }

  $effect(() => {
    void origin;
    if (!open) return;
    untrack(() => {
      failed = false;
      choosing = {};
      void load();
    });
  });

  async function change(kind: MediaDeviceKindView, value: string) {
    if (busy || value === (chosen(kind) ?? AUTOMATIC)) return;
    busy = true;
    failed = false;
    choosing = { ...choosing, [kind]: value };
    failed = !(await mediaDevices.set(origin, kind, value === AUTOMATIC ? null : value));
    await load();
    choosing = {};
    busy = false;
  }

  /** The nearest box that clips or scrolls what is in it: the site panel. */
  function clipOf(from: HTMLElement): HTMLElement | null {
    for (let node = from.parentElement; node; node = node.parentElement) {
      if (getComputedStyle(node).overflowY !== "visible") return node;
    }
    return null;
  }

  /** Places the list before it shows: under its control where it fits or
   *  where there is more room than above, else over it; never past the
   *  panel's edges, scrolling its own rows where it is longer than that. */
  function place(kind: MediaDeviceKindView) {
    const row = rows[kind];
    const trigger = row?.querySelector<HTMLElement>(".device-trigger");
    const list = row?.querySelector<HTMLElement>(".device-list");
    if (!row || !trigger || !list) return;
    const clip = clipOf(row);
    const top = clip ? clip.getBoundingClientRect().top + clip.clientTop : 0;
    const bottom = top + (clip ? clip.clientHeight : window.innerHeight);
    const box = trigger.getBoundingClientRect();
    const below = bottom - box.bottom - GAP * 2;
    const above = box.top - top - GAP * 2;
    // Shut, the list has no height and no block padding: its rows'
    // height, and the padding it opens with, is what it needs.
    const need =
      list.scrollHeight + 2 * Number.parseFloat(getComputedStyle(list).paddingInlineStart);
    const up = need > below && above > below;
    places = { ...places, [kind]: { up, room: Math.max(0, Math.floor(up ? above : below)) } };
    // The keyboard lands on the device in use, after the menu has put it on
    // its first row.
    queueMicrotask(() =>
      queueMicrotask(() =>
        list.querySelector<HTMLElement>('[role="menuitem"][aria-current="true"]')?.focus(),
      ),
    );
  }
</script>

{#if view?.supported && wanted}
  <section
    class="devices"
    aria-label={m.site_devices_title()}
    aria-busy={busy || undefined}
    data-testid="site-devices"
  >
    <h3>{m.site_devices_title()}</h3>
    {#each KINDS as kind (kind)}
      {@const options = optionsFor(kind)}
      {@const value = choosing[kind] ?? chosen(kind) ?? AUTOMATIC}
      {@const current = currentOf(options, value)}
      {@const spoken = current.detail
        ? m.site_device_automatic_named({ device: current.detail })
        : current.label}
      {@const at = places[kind]}
      <div
        class="device"
        data-kind={kind}
        bind:this={rows[kind]}
        style:--list-top={at?.up ? "auto" : `calc(100% + ${GAP}px)`}
        style:--list-bottom={at?.up ? `calc(100% + ${GAP}px)` : "auto"}
        style:--list-room={at ? `${at.room}px` : "none"}
      >
        <span class="name" aria-hidden="true">{names[kind]()}</span>
        <Disclosure
          menu
          label={m.site_device_menu({ kind: names[kind](), device: spoken })}
          triggerTitle={spoken}
          triggerClass="device-trigger ui-control ui-shine ui-shine-press"
          panelClass={at?.up ? "device-list device-list-up" : "device-list"}
          onopen={() => place(kind)}
        >
          {#snippet trigger()}<span class="value">{current.label}</span><svg
              class="chevron"
              aria-hidden="true"
              viewBox="0 0 12 16"
              width="11"
              height="14"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linecap="round"
              stroke-linejoin="round"><path d="M3 6.5L6 3.5l3 3" /><path d="M3 9.5l3 3 3-3" /></svg
            >{/snippet}
          <div class="options">
            {#each options as option (option.value)}
              {@const on = option.value === value}
              <button
                type="button"
                role="menuitem"
                class="ui-menu-item option"
                aria-current={on || undefined}
                onclick={() => void change(kind, option.value)}
              >
                <span class="option-text"
                  ><span class="option-name">{option.label}</span>{#if option.detail}<span
                      class="option-detail">{option.detail}</span
                    >{/if}</span
                >
                <!-- The mark's column is always there, so no name moves with the choice. -->
                <span class="ui-menu-mark" aria-hidden="true"
                  >{#if on}<svg
                      viewBox="0 0 12 12"
                      width="12"
                      height="12"
                      fill="none"
                      stroke="currentColor"
                      ><path
                        d="M2 6.3l2.7 2.7L10 3.4"
                        stroke-width="1.7"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                      /></svg
                    >{/if}</span
                >
              </button>
            {/each}
          </div>
        </Disclosure>
      </div>
    {/each}
    <!-- One slot for every note, as tall as the longest of them at this width
         and in this language, so a note that comes, goes or wraps moves
         nothing (DEC-022). The unseen ones only hold the room. -->
    <div class="notes">
      <p class="note" class:error={failed} role={failed ? "alert" : undefined}>{note}</p>
      {#each rooms as room (room)}
        <span class="note-room" aria-hidden="true" data-text={room()}></span>
      {/each}
    </div>
  </section>
{/if}

<style>
  .devices {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }

  h3 {
    display: flex;
    align-items: center;
    min-block-size: 24px;
    margin: 0;
    padding-inline: var(--menu-item-inset);
    color: var(--color-faint);
    font-size: var(--text-caption);
    font-weight: 550;
    letter-spacing: 0.01em;
  }

  /* The name over its control, both from the edge the panel's rows start
     at, and the control as wide as the panel, so a device's name has all of
     the panel's width in every language. */
  .device {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
    padding: 2px var(--menu-item-inset) 6px;
  }

  .name {
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
    line-height: 16px;
  }

  /* The one control height, on the shine plate, as the shared Select draws
     its trigger: the value from the start, the double chevron at the end. */
  .device :global(.device-trigger) {
    flex: 1;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
    padding-inline: var(--control-inset) 10px;
    font-weight: 450;
  }

  .value {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chevron {
    flex: none;
    color: var(--color-muted);
  }

  /* As wide as its control and laid over the panel, under the control or
     over it, never past the panel's edges: the panel keeps its size and
     never scrolls because a list opened. Shut, it takes no room at all, so
     even hidden it cannot reach past the panel's foot; it shuts at once. */
  .device :global(.device-list) {
    display: flex;
    flex-direction: column;
    inset-inline: 0;
    top: 0;
    bottom: auto;
    width: auto;
    min-width: 0;
    max-width: none;
    max-block-size: 0;
    padding-block: 0;
    background: var(--color-float);
  }

  .device :global(.device-list:not([data-open="true"])) {
    transition: none;
  }

  .device :global(.device-list[data-open="true"]) {
    top: var(--list-top);
    bottom: var(--list-bottom);
    max-block-size: var(--list-room);
    padding-block: var(--menu-pad);
  }

  .device :global(.device-list-up) {
    transform-origin: bottom left;
  }

  .device :global(.device-list-up:not([data-open="true"])) {
    translate: 0 4px;
  }

  /* The rows scroll inside the menu's padding when the panel is short. */
  .options {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .option {
    flex: none;
    inline-size: 100%;
    border: 0;
    background: transparent;
    font: inherit;
    font-size: var(--text-body);
    text-align: start;
  }

  .option:is(:hover, :focus-visible) {
    background: var(--row-active);
  }

  .option:active {
    background: var(--row-pressed);
  }

  /* A long name wraps rather than being cut; Automatic names, under it,
     the device it picks now. */
  .option-text {
    display: grid;
    flex: 1;
    gap: 1px;
    min-width: 0;
  }

  .option-name,
  .option-detail {
    overflow-wrap: anywhere;
  }

  .option-detail {
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 16px;
  }

  .notes {
    display: grid;
  }

  .note,
  .note-room {
    grid-area: 1 / 1;
    min-block-size: 16px;
    margin: 0;
    padding: 0 var(--menu-item-inset);
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 16px;
  }

  .error {
    color: var(--color-danger);
  }

  .note-room {
    visibility: hidden;
  }

  .note-room::before {
    content: attr(data-text);
  }

  @media (forced-colors: active) {
    .option:is(:hover, :focus-visible) {
      background: Highlight;
      color: HighlightText;
    }
  }
</style>
