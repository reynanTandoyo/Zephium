<script lang="ts">
  let { tab, serial = null }: { tab: string; serial?: number | null } = $props();
</script>

<p data-pdf-stub>{tab} {serial ?? "none"}</p>
