<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import "$shared/ui/Shine/shine.css";
  import "./assist.css";

  let { app, oncontinue, oncancel }: { app: string; oncontinue: () => void; oncancel: () => void } =
    $props();

  let actions = $state<HTMLElement>();

  // Nothing leaves for the AI app until the person continues, so focus starts
  // on the first button (Continue); Cancel and Escape stop the request.
  onMount(() => {
    actions?.querySelector<HTMLElement>("button")?.focus();
  });

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.isComposing) return;
    event.preventDefault();
    event.stopPropagation();
    oncancel();
  }
</script>

<div
  class="notice assist-card ui-shine assist-rise"
  role="alertdialog"
  aria-labelledby="mail-notice-title"
  aria-describedby="mail-notice-body"
  tabindex="-1"
  onkeydown={keydown}
>
  <h4 id="mail-notice-title">{m.assist_mail_notice_title({ app })}</h4>
  <p id="mail-notice-body">{m.assist_mail_notice_body({ app })}</p>
  <div class="assist-actions" bind:this={actions}>
    <Button variant="primary" size="compact" onclick={oncontinue}
      >{m.assist_mail_notice_continue()}</Button
    >
    <Button size="compact" onclick={oncancel}>{m.assist_mail_notice_cancel()}</Button>
  </div>
</div>

<style>
  .notice {
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
</style>
