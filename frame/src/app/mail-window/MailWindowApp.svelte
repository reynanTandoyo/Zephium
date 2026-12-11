<!--
  The page of a popped-out mail window (T-714). It takes what the window
  shows from native once, applies the appearance and language the other
  windows use, and asks native to show the window once its first frame is
  drawn. A reload finds nothing to show and closes the window.
-->
<script lang="ts">
  import "$styles/mail-window.css";
  import { onMount, tick } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { commands, type MailWindowRequestV1 } from "$shared/ipc/bindings";
  import { events } from "$shared/ipc/native-events";
  import { theme } from "$domain/appearance";
  import { loadMailWindow } from "$features/mail";
  import * as m from "$shared/i18n/messages";
  import { applyLanguage } from "$shared/lib/locale.svelte";
  import LazyView from "$shared/ui/LazyView";
  import RenderBoundary from "$shared/ui/RenderBoundary";

  let request = $state.raw<MailWindowRequestV1 | null>(null);

  function close() {
    void getCurrentWindow()
      .close()
      .catch(() => {});
  }

  onMount(() => {
    let disposed = false;
    let stopUi: (() => void) | null = null;
    void (async () => {
      try {
        stopUi = await events.uiCommand.listen(({ payload }) => {
          const look = theme.customizationKeys.find((key) =>
            payload.startsWith(`preference.${key}=`),
          );
          if (look) theme.customize(look, payload.slice(`preference.${look}=`.length));
          if (payload.startsWith("preference.ui.language="))
            void applyLanguage(payload.slice("preference.ui.language=".length));
        });
        await theme.init();
        const [language, ...look] = await Promise.all([
          commands.settingGet("ui.language").catch(() => null),
          ...theme.customizationKeys.map((key) => commands.settingGet(key).catch(() => null)),
        ]);
        theme.customizationKeys.forEach((key, index) => {
          const value = look[index];
          if (value != null) theme.customize(key, value);
        });
        await applyLanguage(language);
        const handed = await commands.mailWindowRequest().catch(() => null);
        if (disposed) return;
        if (!handed) {
          close();
          return;
        }
        request = handed;
        await tick();
        if (disposed) return;
        void document.documentElement.getBoundingClientRect();
        await commands.mailWindowReady();
      } catch {
        close();
      }
    })();
    return () => {
      disposed = true;
      stopUi?.();
      theme.dispose();
    };
  });
</script>

<RenderBoundary title={m.surface_render_failed()} retryLabel={m.surface_retry()}>
  {#if request}
    {@const handed = request}
    <LazyView
      loader={loadMailWindow}
      loadingLabel={m.mail_loading()}
      failureLabel={m.mail_window_failed()}
      retryLabel={m.mail_retry()}
    >
      {#snippet children(MailWindow)}<MailWindow request={handed} onclose={close} />{/snippet}
    </LazyView>
  {/if}
</RenderBoundary>
