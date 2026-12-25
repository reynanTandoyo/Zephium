<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadMailContactsSettings } from "$features/mail";
  import LazyView from "$shared/ui/LazyView";
</script>

<!-- The page and its tab name the part already, so its own title rests here and
     its card looks like every other settings card (T-1203). -->
<div class="body">
  <LazyView
    loader={loadMailContactsSettings}
    loadingLabel={m.surface_loading()}
    failureLabel={m.surface_render_failed()}
    retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
  >
</div>

<style>
  .body :global(.contacts) {
    border: 0;
    background: var(--color-surface);
  }

  .body :global(.contacts > h3) {
    display: none;
  }
</style>
