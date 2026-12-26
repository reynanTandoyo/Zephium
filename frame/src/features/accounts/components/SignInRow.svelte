<!--
  "Sign in again" as a row of a sidebar (T-1251), and its way out: once the
  server has accepted, the row says so for a moment and folds away by itself.
  It waits while the pointer or the keyboard is on the account, so no folder
  moves away under a click.
-->
<script lang="ts">
  import { onDestroy, untrack, type ComponentProps } from "svelte";
  import SignInAgain from "./SignInAgain.svelte";

  let {
    failed,
    class: className = "",
    ...rest
  }: Omit<ComponentProps<typeof SignInAgain>, "row" | "failed"> & {
    failed: boolean;
    class?: string;
  } = $props();

  const SHOWN_MS = 3_000;
  const FOLD_MS = 200;
  const LOOK_MS = 300;
  /** After this it goes whatever the pointer does. */
  const LONGEST_MS = 30_000;

  let root = $state<HTMLElement | null>(null);
  let thanking = $state(false);
  let leaving = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let wasFailed = false;

  function inUse(): boolean {
    const account = root?.closest("section") ?? root;
    if (!account) return false;
    return (
      account.matches(":hover") || (document.hasFocus() && account.contains(document.activeElement))
    );
  }

  function leave(since: number) {
    if (inUse() && Date.now() - since < LONGEST_MS) {
      timer = setTimeout(() => leave(since), LOOK_MS);
      return;
    }
    leaving = true;
    timer = setTimeout(() => {
      thanking = false;
      leaving = false;
    }, FOLD_MS);
  }

  $effect.pre(() => {
    const now = failed;
    untrack(() => {
      if (now === wasFailed) return;
      clearTimeout(timer);
      leaving = false;
      thanking = wasFailed && !now;
      wasFailed = now;
      if (thanking) {
        const since = Date.now();
        timer = setTimeout(() => leave(since), SHOWN_MS);
      }
    });
  });
  onDestroy(() => clearTimeout(timer));
</script>

{#if failed || thanking}
  <div class={["fold", className]} class:leaving bind:this={root}>
    <div class="inner"><SignInAgain {...rest} {failed} row /></div>
  </div>
{/if}

<style>
  .fold {
    display: grid;
    grid-template-rows: 1fr;
    min-inline-size: 0;
    transition:
      grid-template-rows 200ms var(--ease-out),
      opacity 200ms var(--ease-out);
  }

  .fold.leaving {
    grid-template-rows: 0fr;
    opacity: 0;
  }

  .inner {
    min-block-size: 0;
    min-inline-size: 0;
    overflow: hidden;
  }

  @media (prefers-reduced-motion: reduce) {
    .fold {
      transition: none;
    }
  }
</style>
