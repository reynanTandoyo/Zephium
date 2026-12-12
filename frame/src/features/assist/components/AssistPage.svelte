<script lang="ts">
  import { untrack } from "svelte";
  import { surface } from "$domain/surface";
  import { tabs } from "$domain/tabs";
  import { editTool, toolSession } from "$session/tool-drafts.svelte";
  import AssistPageFrame from "./AssistPageFrame.svelte";
  import AssistPanel from "./AssistPanel.svelte";

  /**
   * Ask Zephium in full (T-793, DEC-088): the side panel's own chat on a page
   * of its own. It reads the panel's draft and shares its session, so opening
   * it in full or docking it back keeps the chat, the draft, the place in the
   * thread and an answer still being written.
   */
  const profile = tabs.profile()?.id ?? "unbound";
  const view = untrack(() => toolSession(profile, "ai"));
</script>

<AssistPanel
  Frame={AssistPageFrame}
  layout="page"
  tool="ai"
  {profile}
  state={view}
  edit={(patch) => editTool(view, patch)}
  onclose={() => void surface.close()}
/>
