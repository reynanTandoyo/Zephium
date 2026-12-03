<script lang="ts">
  import { PinnedExtensions } from "$features/extensions";
  import { Dock } from "$features/dock";

  let { compact = false, dir = "ltr" }: { compact?: boolean; dir?: "ltr" | "rtl" } = $props();
</script>

<!-- A column as tall as the sidebar, the dock at its foot as in the shell. -->
<div
  {dir}
  data-column
  style="display:flex;flex-direction:column;justify-content:flex-end;block-size:600px;inline-size:{compact
    ? 56
    : 260}px;"
>
  <Dock {compact} tools={false}>
    {#snippet pins()}<PinnedExtensions {compact} />{/snippet}
    {#snippet sites()}<div data-essentials style="block-size:44px;inline-size:100%"></div>{/snippet}
  </Dock>
</div>
