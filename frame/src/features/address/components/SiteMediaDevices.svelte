<script lang="ts">
  import { untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import type { MediaDeviceKindView, SiteMediaDevicesView } from "$shared/ipc/bindings";
  import { mediaDevices } from "$domain/permissions";

  /** Fork (T-787): which camera and microphone the site uses. It reads them
   *  each time `open` turns true, and never while closed; it draws nothing
   *  where the system, not Zephium, asks which device to use. The automatic
   *  choice is the built-in camera (DEC-083). The list is the platform's own
   *  pop-up: it stays inside the site panel, and keeps the panel's chunk
   *  small. */
  let { origin, open }: { origin: string; open: boolean } = $props();

  const AUTOMATIC = "";
  const KINDS: readonly MediaDeviceKindView[] = ["camera", "microphone"];
  const names: Record<MediaDeviceKindView, () => string> = {
    camera: m.pref_privacy_camera,
    microphone: m.pref_privacy_microphone,
  };

  let view = $state.raw<SiteMediaDevicesView | null>(null);
  let busy = $state(false);
  let failed = $state(false);
  // What was just picked, shown until it is saved; a change that did not go
  // through puts the control back to what is.
  let choosing = $state.raw<Partial<Record<MediaDeviceKindView, string>>>({});
  let latest = 0;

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

  function optionsFor(kind: MediaDeviceKindView) {
    const listed = (kind === "camera" ? devices?.cameras : devices?.microphones) ?? [];
    const current = chosen(kind);
    // A chosen device that is not plugged in, or that this page cannot name
    // yet, stays on the list so the choice can be seen and undone.
    const labels = current !== null && !listed.includes(current) ? [...listed, current] : listed;
    const named = kind === "camera" ? (devices?.automatic_camera ?? null) : null;
    return [
      {
        value: AUTOMATIC,
        label: named ? m.site_device_automatic_named({ device: named }) : m.site_device_automatic(),
      },
      ...labels.map((label) => ({ value: label, label })),
    ];
  }

  async function load() {
    const mine = ++latest;
    const next = await mediaDevices.get(origin);
    if (mine !== latest) return;
    view = next;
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
</script>

{#if view?.supported}
  <section
    class="devices"
    aria-label={m.site_devices_title()}
    aria-busy={busy || undefined}
    data-testid="site-devices"
  >
    <h3>{m.site_devices_title()}</h3>
    {#each KINDS as kind (kind)}
      <div class="row">
        <span class="name" aria-hidden="true">{names[kind]()}</span>
        <select
          class="device ui-control ui-shine ui-shine-press"
          aria-label={names[kind]()}
          disabled={busy}
          value={choosing[kind] ?? chosen(kind) ?? AUTOMATIC}
          onchange={(event) => void change(kind, event.currentTarget.value)}
        >
          {#each optionsFor(kind) as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </select>
      </div>
    {/each}
    <!-- One slot for every note, so a note that comes or goes moves nothing. -->
    <p class="note" class:error={failed} role={failed ? "alert" : undefined}>{note}</p>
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

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-block-size: var(--menu-row);
    padding: 2px var(--menu-item-inset);
  }

  .name {
    flex: 1 1 0;
    min-inline-size: 0;
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 450;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* A long device name ends in an ellipsis; the row keeps its height. */
  .device {
    flex: 0 1 auto;
    justify-content: flex-start;
    min-inline-size: 0;
    max-inline-size: 65%;
    overflow: hidden;
    font-weight: 450;
    text-overflow: ellipsis;
  }

  .note {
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
</style>
