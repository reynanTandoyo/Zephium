<script lang="ts">
  import type { ComponentProps } from "svelte";
  import ToolFrame from "$features/tools/components/ToolFrame.svelte";

  // The panel is tested inside the app's own tool frame, so a menu or header
  // bug in the frame cannot hide behind a lookalike (T-427). The frame already
  // carries the heading, More menu, Close and the footer the panel fills.
  let props: ComponentProps<typeof ToolFrame> = $props();
</script>

<ToolFrame {...props} />
