<!--
  Calendar's keyboard shortcuts (T-730), shown in the side panel when the
  person presses ?. The keys themselves are handled by CalendarPage.
-->
<script lang="ts">
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import IconButton from "$shared/ui/IconButton";
  import KeyHint from "$shared/ui/KeyHint";

  let { onclose }: { onclose: () => void } = $props();

  const rows: { keys: string[]; label: () => string }[] = [
    { keys: ["T"], label: m.calendar_keys_today },
    { keys: ["N", "J", "→"], label: m.calendar_keys_next },
    { keys: ["P", "K", "←"], label: m.calendar_keys_previous },
    { keys: ["G"], label: m.calendar_go_to_date },
    { keys: ["D"], label: m.calendar_view_day },
    { keys: ["X"], label: m.calendar_keys_days },
    { keys: ["W"], label: m.calendar_view_week },
    { keys: ["M"], label: m.calendar_view_month },
    { keys: ["Y"], label: m.calendar_view_year },
    { keys: ["A"], label: m.calendar_view_agenda },
    { keys: ["C"], label: m.calendar_new_event },
    { keys: ["⌫"], label: m.calendar_keys_delete },
    { keys: ["Esc"], label: m.calendar_keys_close },
    { keys: ["?"], label: m.calendar_keys_title },
  ];
</script>

<section class="keys" aria-label={m.calendar_keys_title()}>
  <header>
    <h2>{m.calendar_keys_title()}</h2>
    <IconButton icon={Cancel01Icon} label={m.calendar_close()} onclick={onclose} />
  </header>
  <dl>
    {#each rows as row (row.keys.join())}
      <div class="row">
        <dt>{row.label()}</dt>
        <dd><KeyHint keys={row.keys} /></dd>
      </div>
    {/each}
  </dl>
</section>

<style>
  .keys {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: var(--text-title);
    font-weight: 600;
  }

  dl {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 4px 0;
  }

  dt {
    color: var(--color-text);
  }

  dd {
    margin: 0;
  }
</style>
