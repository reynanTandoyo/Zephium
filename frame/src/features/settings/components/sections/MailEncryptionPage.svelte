<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadMailEncryptionSettings } from "$features/mail";
  import LazyView from "$shared/ui/LazyView";
</script>

<!-- The part draws its own card, so no group wraps it. -->
<div class="body">
  <LazyView
    loader={loadMailEncryptionSettings}
    loadingLabel={m.surface_loading()}
    failureLabel={m.surface_render_failed()}
    retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
  >
</div>

<style>
  .body {
    padding: 14px 16px;
  }
</style>
