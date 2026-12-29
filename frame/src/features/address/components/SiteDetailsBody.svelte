<script lang="ts">
  import {
    Add01Icon,
    CookieIcon,
    FileSearchIcon,
    MinusSignIcon,
    QrCodeIcon,
    ZoomInAreaIcon,
  } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { clearRequest, pageSite } from "$domain/site-data";
  import { tabs } from "$domain/tabs";
  import { commands } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import type { Component } from "svelte";
  import type { SitePage } from "../lib/address-model";
  import { findFreeCopy, type FreeCopyOutcome } from "../lib/free-copy";
  import { qrRequest } from "../lib/qr-request.svelte";
  import SiteBoost from "./SiteBoost.svelte";
  import SiteMediaDevices from "./SiteMediaDevices.svelte";
  import SitePermissions from "./SitePermissions.svelte";

  /** The decisions the site has, how far the page is zoomed, and its data:
   *  one section of the panel, whatever of them there is. */
  let {
    page,
    open,
    manager,
  }: {
    page: SitePage;
    open: boolean;
    /** The password manager choice, loaded with this panel from its own chunk
     *  (it pulls in the extensions domain, which this panel does not need). */
    manager?: Component<{ host: string }> | null;
  } = $props();

  let site = $derived(pageSite(page.url));
  let devicesAsked = $state(false);
  const Manager = $derived(manager ?? null);
  let zoomed = $derived(page.zoom !== null && page.zoom !== page.standardZoom);
  // The row that stepped the page back to the default stays until the panel
  // closes, so the control pressed is not taken from under the pointer.
  let stayed = $state(false);
  $effect(() => {
    if (!open) stayed = false;
    else if (zoomed) stayed = true;
  });

  const step = (command: string) => void commands.runCommand(command);

  const tab = $derived(tabs.activeId());
  const here = () => `${tabs.activeId()}\n${page.url}`;
  // The last search, and the tab and page it was for: on any other it says
  // nothing and holds no click back.
  let search = $state.raw<{ at: string; outcome: FreeCopyOutcome | "searching" } | null>(null);
  const outcome = $derived(search?.at === `${tab}\n${page.url}` ? search.outcome : null);
  const freeCopyTexts = $derived([
    { shown: outcome === null || outcome === "found", text: m.free_copy_find() },
    { shown: outcome === "searching", text: m.free_copy_searching() },
    { shown: outcome === "none", text: m.free_copy_none() },
    { shown: outcome === "no_article", text: m.free_copy_no_article() },
    { shown: outcome === "failed", text: m.free_copy_failed() },
  ]);

  async function findCopy(id: string) {
    if (outcome === "searching") return;
    const at = here();
    const asked = { at, outcome: "searching" as const };
    search = asked;
    const ended = await findFreeCopy(id, () => here() === at);
    if (search !== asked) return;
    search = ended === null ? null : { at, outcome: ended };
  }
</script>

<div class="details">
  {#if site && !page.privateWindow}
    <SitePermissions
      origin={site.origin}
      {open}
      capture={page.capture}
      ondecided={(kinds) =>
        (devicesAsked = kinds.includes("camera") || kinds.includes("microphone"))}
    />
  {/if}

  {#if site}
    <SiteMediaDevices
      origin={site.origin}
      {open}
      capture={page.capture}
      asked={devicesAsked && !page.privateWindow}
    />
  {/if}

  {#if zoomed || stayed}
    <div class="zoom" role="group" aria-label={m.site_info_zoom()}>
      <span class="ui-menu-icon" aria-hidden="true" title={m.site_info_zoom()}
        ><Icon icon={ZoomInAreaIcon} size={16} /></span
      >
      <output aria-live="polite"
        >{m.zoom_percent({ percent: page.zoom ?? page.standardZoom })}</output
      >
      <div class="controls">
        <IconButton
          icon={MinusSignIcon}
          size={14}
          buttonSize={26}
          label={m.command_zoom_out()}
          onclick={() => step("zoom.out")}
        />
        <IconButton
          icon={Add01Icon}
          size={14}
          buttonSize={26}
          label={m.command_zoom_in()}
          onclick={() => step("zoom.in")}
        />
        <Button size="compact" onclick={() => step("zoom.reset")}>{m.zoom_reset()}</Button>
      </div>
    </div>
  {/if}

  {#if site && !page.privateWindow && Manager}
    <Manager host={site.host} />
  {/if}

  {#if site && !page.privateWindow}
    <SiteBoost {open} zoom={page.zoom} standardZoom={page.standardZoom} />
  {/if}

  {#if site}
    <button
      type="button"
      class="ui-menu-item row"
      data-dismiss
      onclick={() => void qrRequest.open(page.url)}
    >
      <span class="ui-menu-icon" aria-hidden="true"><Icon icon={QrCodeIcon} size={16} /></span>
      <span class="label">{m.native_show_qr_code()}</span>
    </button>
  {/if}

  {#if site && !page.privateWindow && tab}
    <button
      type="button"
      class="ui-menu-item row"
      title={m.free_copy_help()}
      aria-disabled={outcome === "searching"}
      onclick={() => void findCopy(tab)}
    >
      <span class="ui-menu-icon" aria-hidden="true"><Icon icon={FileSearchIcon} size={16} /></span>
      <!-- Every text takes the same cell, so the line is as tall as the longest
           and nothing below it moves when the answer comes. -->
      <span class="label texts" aria-live="polite">
        {#each freeCopyTexts as { shown, text } (text)}
          <span class:unshown={!shown}>{text}</span>
        {/each}
      </span>
    </button>
  {/if}

  {#if !page.privateWindow}
    <button
      type="button"
      class="ui-menu-item row"
      data-dismiss
      onclick={() => clearRequest.ask(page.url)}
    >
      <span class="ui-menu-icon" aria-hidden="true"><Icon icon={CookieIcon} size={16} /></span>
      <span class="label">{m.site_info_clear_data()}</span>
    </button>
  {/if}
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-inline-size: 0;
  }

  .details:not(:has(*)) {
    display: none;
  }

  /* Its level is the name: the icon says what it is the level of. */
  .zoom {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 10px;
    min-block-size: var(--menu-row);
    padding-inline: var(--menu-item-inset);
  }

  output {
    flex: 1 0 auto;
    color: var(--color-text);
    font-size: var(--text-body);
    font-variant-numeric: tabular-nums;
    font-weight: 450;
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-inline-start: auto;
  }

  .row {
    inline-size: 100%;
    border: 0;
    background: transparent;
    font: inherit;
    font-size: var(--text-body);
    font-weight: 450;
    text-align: start;
  }

  .row:focus-visible,
  .row:hover {
    background: var(--row-active);
  }

  .row:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .row:is(:hover, :focus-visible) .ui-menu-icon {
    color: var(--color-text);
  }

  .label {
    flex: 1;
    min-inline-size: 0;
    text-wrap: balance;
  }

  .texts {
    display: grid;
    align-items: center;
  }

  .texts > span {
    grid-area: 1 / 1;
  }

  .unshown {
    visibility: hidden;
  }
</style>
