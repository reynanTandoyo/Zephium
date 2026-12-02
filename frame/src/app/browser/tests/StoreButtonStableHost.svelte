<script lang="ts">
  import { AddressField } from "$features/address";
  import { StoreInstallRail } from "$features/webext";

  let { compact = false }: { compact?: boolean } = $props();
</script>

<div data-column style="width: 240px; display: flex; flex-direction: column">
  <AddressField {compact} />
  {#if compact}<StoreInstallRail />{/if}
  <ul data-tab-list style="margin: 0; padding: 0"><li style="height: 30px">Tab</li></ul>
</div>
