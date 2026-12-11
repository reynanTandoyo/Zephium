<script lang="ts">
  import { SidebarLeftIcon } from "@hugeicons/core-free-icons";
  import IconButton from "$shared/ui/IconButton";
  import * as m from "$shared/i18n/messages";
  import { dock, type ToolKind } from "./tools.svelte";

  /** `before` runs first and may refuse (false), e.g. to save what the page holds. */
  let { tool, before }: { tool: ToolKind; before?: () => boolean | Promise<boolean> } = $props();
</script>

<!-- A tool open as a full page turns back into the side panel (T-742, DEC-075). -->
<IconButton
  icon={SidebarLeftIcon}
  label={m.tool_dock_panel()}
  onclick={async () => {
    if (before && !(await before())) return;
    dock(tool);
  }}
/>
