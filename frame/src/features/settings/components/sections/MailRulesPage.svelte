<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadMailRulesSettings } from "$features/mail";
  import LazyView from "$shared/ui/LazyView";
</script>

<!-- The page and its tab name the part already, so its own title rests here and
     its card looks like every other settings card (T-1203). -->
<div class="body">
  <LazyView
    loader={loadMailRulesSettings}
    loadingLabel={m.surface_loading()}
    failureLabel={m.surface_render_failed()}
    retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
  >
</div>

<style>
  .body :global(.rules) {
    border: 0;
    background: var(--color-surface);
  }

  .body :global(.rules > h3) {
    display: none;
  }
</style>
