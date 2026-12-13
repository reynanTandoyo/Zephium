<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadCalendarSettings } from "$features/calendar";
  import LazyView from "$shared/ui/LazyView";
  import SettingsGroup from "$shared/ui/SettingsGroup";
</script>

<SettingsGroup title={m.calendar_accounts_title()}>
  <div class="body">
    <LazyView
      loader={loadCalendarSettings}
      loadingLabel={m.surface_loading()}
      failureLabel={m.surface_render_failed()}
      retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
    >
  </div>
</SettingsGroup>

<style>
  .body {
    padding: 14px 16px;
  }
</style>
