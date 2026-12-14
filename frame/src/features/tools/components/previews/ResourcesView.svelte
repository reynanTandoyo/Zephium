<!--
  Resources in the tool column (T-837): Zephium's use of this computer, live
  while open. Full mode opens the page with every column.
-->
<script lang="ts">
  import type { ToolHostProps } from "$session/tool-drafts.svelte";
  import { surface as browser } from "$domain/surface";
  import { loadResourcesPanel } from "$features/resources";
  import LazyView from "$shared/ui/LazyView";
  import * as m from "$shared/i18n/messages";
  import ToolFrame from "../ToolFrame.svelte";
  let props: ToolHostProps = $props();

  // The page is the same numbers with more columns, so the panel does not stay
  // open behind it.
  function expand() {
    void browser.open("resources");
    props.onclose();
  }
</script>

<ToolFrame {...props} caption={false} onexpand={expand}>
  <LazyView
    loader={loadResourcesPanel}
    loadingLabel={m.panel_loading()}
    failureLabel={m.panel_load_failed()}
    retryLabel={m.panel_retry()}>{#snippet children(Panel)}<Panel />{/snippet}</LazyView
  >
</ToolFrame>
