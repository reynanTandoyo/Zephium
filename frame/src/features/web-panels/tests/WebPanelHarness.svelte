<script lang="ts">
  import WebPanelSlot from "../components/WebPanelSlot.svelte";

  let {
    url,
    profile = "p1",
    onclose,
    onunpin,
  }: {
    url: string;
    profile?: string;
    onclose: () => void;
    onunpin: (url: string) => void;
  } = $props();
</script>

<!-- The tool column gives the slot a fixed box, as the sidebar's tool host does. -->
<div style="position: absolute; left: 64px; top: 40px; width: 336px; height: 600px;">
  <WebPanelSlot {url} {profile} {onclose} {onunpin} />
</div>
