<!--
  Settings > Accounts (T-234): one list of every mail and calendar account,
  Google, Microsoft and password mailboxes alike, with a Mail and a Calendar
  switch on each, and the one form that adds an account. The page follows the
  feature switches: it is there while Mail or Calendar is on.
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadAccountsSettings } from "$features/accounts";
  import LazyView from "$shared/ui/LazyView";
  import SettingsGroup from "$shared/ui/SettingsGroup";
</script>

<SettingsGroup title={m.section_accounts()} description={m.accounts_page_note()}>
  <div class="body">
    <LazyView
      loader={loadAccountsSettings}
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
