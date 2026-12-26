<!--
  Settings > Passwords and extensions (T-1217, T-1252): the password manager and
  which one a website uses, passkeys, VPN extensions, every other extension and
  the way to the extension manager.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { webext } from "$domain/webext";
  import OtherExtensions from "../OtherExtensions.svelte";
  import PasskeysGroup from "../PasskeysGroup.svelte";
  import PasswordManagerGroup from "../PasswordManagerGroup.svelte";
  import PasswordManagerSites from "../PasswordManagerSites.svelte";
  import VpnGroup from "../VpnGroup.svelte";

  onMount(() => void webext.refresh());
</script>

<PasswordManagerGroup />
<PasswordManagerSites />
<PasskeysGroup />
<VpnGroup />
<OtherExtensions />
