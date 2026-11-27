<script lang="ts">
  import SettingsDialog from "../components/SettingsDialog.svelte";
  let open = $state(true);
  let pending = $state(true);
  let failed = $state(false);
</script>

<SettingsDialog
  bind:open={
    () => open,
    (next) => {
      if (!pending) open = next;
    }
  }
  title="Clear site data"
>
  {#if failed}<p role="alert">Clear failed. Try again.</p>{/if}
  <button
    type="button"
    onclick={() => {
      pending = false;
      failed = true;
    }}>Finish with failure</button
  >
</SettingsDialog>
