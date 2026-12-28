<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { loadMailSettings } from "$features/mail";
  import LazyView from "$shared/ui/LazyView";
</script>

<LazyView
  loader={loadMailSettings}
  loadingLabel={m.surface_loading()}
  failureLabel={m.surface_render_failed()}
  retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
>
