<!--
  Resources as a page: the same live body with every column. The toolbar keeps
  the window buttons' corner free; Side panel goes back to the panel.
-->
<script lang="ts">
  import { ArrowLeft02Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { surface as browser } from "$domain/surface";
  import ToolDockButton from "$session/ToolDockButton.svelte";
  import IconButton from "$shared/ui/IconButton";
  import ResourcesBody from "./ResourcesBody.svelte";
</script>

<section class="library-shell">
  <header class="internal-toolbar">
    <IconButton
      icon={ArrowLeft02Icon}
      label={m.settings_back()}
      onclick={() => void browser.close()}
    /><span class="toolbar-current">{m.resources_title()}</span><ToolDockButton tool="resources" />
  </header>
  <div class="page">
    <ResourcesBody wide />
  </div>
</section>

<style>
  .page {
    flex: 1;
    min-block-size: 0;
  }
</style>
