<script lang="ts">
  // Fork (batch 18): the browser's startup menus (tabs, sidebar, profile
  // menu, extension buttons) load the shared ContextMenu on first use, so
  // bits-ui stays out of the browser's startup requests (native asset budget).
  import { tick, type ComponentProps } from "svelte";
  import type ContextMenu from "./ContextMenu.svelte";
  import { menuOpening, type MenuOpening } from "./menu-point";

  let props: ComponentProps<typeof ContextMenu> = $props();

  let Loaded = $state<typeof ContextMenu | null>(null);
  let inner = $state<ReturnType<typeof ContextMenu> | undefined>();
  let loading: Promise<void> | null = null;
  let request = 0;

  export function open(event: MouseEvent | KeyboardEvent | MenuOpening) {
    const at = menuOpening(event);
    const mine = ++request;
    if (Loaded && inner) {
      inner.open(at);
      return;
    }
    loading ??= import("./ContextMenu.svelte").then(
      (module) => {
        Loaded = module.default;
      },
      (error: unknown) => {
        // A chunk that failed to load is tried again on the next open.
        loading = null;
        throw error;
      },
    );
    loading
      .then(() => tick())
      .then(() => {
        if (mine === request) inner?.open(at);
      })
      .catch(() => {});
  }
</script>

{#if Loaded}
  <Loaded bind:this={inner} {...props} />
{/if}
