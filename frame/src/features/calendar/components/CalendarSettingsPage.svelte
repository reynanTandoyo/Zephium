<!--
  Calendar's accounts inside Settings: the same list, CalDAV, subscription and
  Microsoft or Google sign-in as the calendar's own accounts panel.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { calendar } from "$domain/calendar";
  import AccountsPanel from "./AccountsPanel.svelte";

  onMount(() => {
    void calendar.init();
  });
</script>

<AccountsPanel embedded />
