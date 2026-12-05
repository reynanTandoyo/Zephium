<script lang="ts">
  import { untrack } from "svelte";
  import MailNotice from "../components/MailNotice.svelte";

  let {
    app,
    oncontinue,
    oncancel,
    open: initial = true,
  }: { app: string; oncontinue: () => void; oncancel: () => void; open?: boolean } = $props();

  let open = $state(untrack(() => initial));
</script>

<div
  id="column"
  style="inline-size: 300px; block-size: 420px; overflow: hidden; position: relative"
>
  <button id="above">Above</button>
  {#if open}
    <MailNotice {app} {oncontinue} {oncancel} />
  {/if}
</div>
<button id="trigger" onclick={() => (open = !open)}>Trigger</button>
