<script lang="ts">
  import Cluster from "$shared/ui/Cluster";
  import Surface from "$shared/ui/Surface";
  import MenuMaterialHost from "./MenuMaterialHost.svelte";
</script>

<p class="text-under">Mail text that must never read through a floating surface.</p>
<MenuMaterialHost />
<Surface elevation="overlay"><span>Overlay card</span></Surface>
<Cluster label="Floating tools" floating><button type="button">Tool</button></Cluster>
