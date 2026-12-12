<!--
  The toolbar's title (T-761): the visible range, in the longest of its forms that fits the
  room the toolbar leaves it, so it reads `7 – 13 Dec` rather than `7 – 13 Dec 2…`. The
  full form stays its name and its tooltip. The room never depends on the text: the title
  takes what the controls leave, so switching views changes only the words, never where
  the controls stand (DEC-022).
-->
<script lang="ts">
  /** The title from its full form down to its shortest. */
  let { forms }: { forms: readonly string[] } = $props();

  let room = $state(0);
  // Each form's laid-out width, by its text, so a view switch never reads another's.
  let widths = $state<Record<string, number>>({});
  const full = $derived(forms[0] ?? "");
  const measured = $derived(room > 0 && forms.every((form) => (widths[form] ?? 0) > 0));
  // Both widths are whole pixels, rounded: a form fits with a pixel to spare. Until the
  // forms are measured the full one stands; the shortest is the last resort, and only
  // then can the ellipsis still show.
  const shown = $derived(
    !measured
      ? full
      : (forms.find((form) => widths[form]! < room) ?? forms[forms.length - 1] ?? ""),
  );
</script>

<div class="calendar-title" bind:clientWidth={room}>
  <h1 aria-label={full} title={shown === full ? undefined : full}>{shown}</h1>
  <div class="measure" aria-hidden="true">
    {#each forms as form (form)}<span bind:offsetWidth={widths[form]}>{form}</span>{/each}
  </div>
</div>

<style>
  /* The title takes what the controls leave and claims no minimum: a minimum would wrap
     the controls after it onto another toolbar line beside the editor and push the grid
     down. Its room never depends on its words, so no view's title moves a control. */
  .calendar-title {
    position: relative;
    flex: 1 1 0;
    min-inline-size: 0;
    margin: 0 8px;
    overflow: hidden;
    font-size: var(--text-title);
    font-weight: 600;
  }

  h1 {
    margin: 0;
    overflow: hidden;
    font-size: inherit;
    font-weight: inherit;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The forms laid out once, unseen, to know which one fits. The layer has no size and
     clips them, so their widths never overflow the title or stretch anything around it. */
  .measure {
    position: absolute;
    inset-block-start: 0;
    inset-inline-start: 0;
    inline-size: 0;
    block-size: 0;
    overflow: hidden;
    visibility: hidden;
    pointer-events: none;
  }

  .measure > span {
    display: block;
    inline-size: max-content;
    white-space: nowrap;
  }
</style>
