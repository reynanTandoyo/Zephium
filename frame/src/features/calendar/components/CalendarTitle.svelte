<!--
  The toolbar's title (T-761): the visible range, in the longest of its forms that fits the
  room the toolbar leaves it, so it reads `7 – 13 Dec` rather than `7 – 13 Dec 2…`. The
  full form stays its name and its tooltip. The room never depends on the text: the title
  takes what the controls leave, with a fixed minimum, so switching views changes only the
  words, never where the controls stand (DEC-022).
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
  .calendar-title {
    position: relative;
    flex: 1 1 0;
    /* The title keeps room for a short form ahead of the controls after it, which wrap
       first. A fixed size, so no view's words move a control. */
    min-inline-size: min(7em, 100%);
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

  /* The forms laid out once, unseen, to know which one fits. */
  .measure {
    position: absolute;
    inset-block-start: 0;
    inset-inline-start: 0;
    visibility: hidden;
    pointer-events: none;
  }

  .measure > span {
    display: block;
    inline-size: max-content;
    white-space: nowrap;
  }
</style>
