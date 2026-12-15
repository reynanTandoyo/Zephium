<script lang="ts">
  import AddressField from "../components/AddressField.svelte";

  let { compact = false, plainTrailing = false }: { compact?: boolean; plainTrailing?: boolean } =
    $props();
</script>

<AddressField {compact}>
  {#snippet trailing(page)}
    {#if plainTrailing}
      <span
        data-trailing
        style="display:inline-block;flex:none;inline-size:26px;block-size:26px"
      ></span>
    {:else}
      <output data-trailing>{JSON.stringify(page)}</output>
    {/if}
  {/snippet}
</AddressField>
