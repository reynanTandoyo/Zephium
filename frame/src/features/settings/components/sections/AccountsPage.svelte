<!--
  Settings > Accounts (T-234): one list of every mail and calendar account,
  Google, Microsoft and password mailboxes alike, with a Mail and a Calendar
  switch on each, and the one form that adds an account. The page follows the
  feature switches: it is there while Mail or Calendar is on. Sign in again on
  a password account opens the page where its password is typed (T-790): the
  mailbox's editor in Settings > Mail, the CalDAV account's in Settings >
  Calendar, each focused by its password request (T-779).
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import type { AccountEntry } from "$domain/accounts";
  import { calendarPasswordRequest } from "$domain/calendar";
  import { passwordRequest } from "$domain/mail";
  import { loadAccountsSettings } from "$features/accounts";
  import LazyView from "$shared/ui/LazyView";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import * as state from "../../lib/settings-state.svelte";

  function askPassword(entry: AccountEntry) {
    if (entry.mail && !entry.mail.oauth) {
      passwordRequest.ask(entry.mail.id);
      state.select("mail");
    } else if (entry.calendar?.kind === "caldav") {
      calendarPasswordRequest.ask(entry.calendar.id);
      state.select("calendar");
    }
  }
</script>

<SettingsGroup title={m.section_accounts()} description={m.accounts_page_note()}>
  <div class="body">
    <LazyView
      loader={loadAccountsSettings}
      loadingLabel={m.surface_loading()}
      failureLabel={m.surface_render_failed()}
      retryLabel={m.surface_retry()}
      >{#snippet children(View)}<View onpassword={askPassword} />{/snippet}</LazyView
    >
  </div>
</SettingsGroup>

<style>
  .body {
    padding: 14px 16px;
  }
</style>
