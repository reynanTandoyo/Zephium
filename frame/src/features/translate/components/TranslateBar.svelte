<script lang="ts">
  import { commands } from "$shared/ipc/bindings";
  import { getLocale } from "$shared/i18n/runtime";
  import * as m from "$shared/i18n/messages";
  import Select from "$shared/ui/Select";
  import { tabs } from "$domain/tabs";
  import { TRANSLATE_TARGETS, languageName } from "$session/translate-languages";
  import {
    closeTranslate,
    showTranslated,
    translatePage,
    translateState,
    type TranslateView,
  } from "$session/translate.svelte";

  let tab = $derived(tabs.activeId());
  let url = $derived(tabs.activeTab()?.url ?? null);
  let view = $derived(translateState.view(tab));
  let locale = $derived(getLocale());

  // A page that navigates is another document: its translation and bar end.
  $effect(() => {
    const current = view;
    const id = tab;
    if (!id || !current || current.phase === "notice" || current.url === null) return;
    if (url !== current.url) void closeTranslate(id);
  });

  let options = $derived(
    TRANSLATE_TARGETS.map((tag) => ({ value: tag, label: languageName(tag, locale) })),
  );

  function name(tag: string): string {
    return languageName(tag, locale);
  }

  function noticeText(outcome: Extract<TranslateView, { phase: "notice" }>): string {
    switch (outcome.outcome) {
      case "same_language":
        return m.translate_same({ language: name(outcome.target) });
      case "nothing_to_translate":
        return m.translate_nothing();
      case "ai_off":
        return m.assist_refusal_off_help();
      case "no_model":
        return m.assist_refusal_no_model_help();
      case "private":
        return m.assist_refusal_private_help();
      case "sensitive":
        return m.assist_refusal_sensitive_help();
      case "not_web":
        return m.translate_not_web();
      case "loading":
        return m.assist_fault_loading();
      case "busy":
        return m.translate_busy();
      case "page_changed":
        return m.translate_page_changed();
      case "model_error":
        return m.translate_model_error();
      case "invalid_language":
      case "failed":
        return m.translate_failed();
    }
  }

  function retarget(target: string) {
    if (!tab) return;
    void translatePage(tab, target, url);
  }

  // The notices another language can resolve: a page already in the target
  // (the target starts as the interface language), or a pass that did not land.
  const retargetable = (outcome: string) =>
    outcome === "same_language" || outcome === "failed" || outcome === "page_changed";

  const settingsFix = (outcome: string) => outcome === "no_model" || outcome === "model_error";
</script>

{#if tab && view}
  <div class="bar" role="status" aria-live="polite" data-translate-bar={view.phase}>
    {#if view.phase === "notice"}
      <p class="text">{noticeText(view)}</p>
      {#if settingsFix(view.outcome)}
        <button
          type="button"
          class="action"
          onclick={() => void commands.runCommand("settings.ai").catch(() => {})}
          >{m.assist_fix_open_models()}</button
        >
      {/if}
      <button type="button" class="action" onclick={() => void closeTranslate(tab)}
        >{m.translate_close()}</button
      >
      {#if retargetable(view.outcome)}
        <div class="language">
          <Select
            label={m.translate_language()}
            {options}
            value={view.target}
            placement="below"
            onchange={retarget}
          />
        </div>
      {/if}
    {:else}
      <span class="text">
        <span class="title"
          >{view.phase === "working"
            ? m.translate_working({ language: name(view.target) })
            : view.phase === "original"
              ? m.translate_showing_original()
              : view.source
                ? m.translate_done_from({ from: name(view.source) })
                : m.translate_done({ language: name(view.target) })}</span
        >
        {#if view.phase !== "working" && view.partial}
          <span class="detail">{m.translate_partial()}</span>
        {/if}
      </span>
      {#if view.phase === "translated"}
        <button type="button" class="action" onclick={() => void showTranslated(tab, false)}
          >{m.translate_show_original()}</button
        >
      {:else if view.phase === "original"}
        <button type="button" class="action" onclick={() => void showTranslated(tab, true)}
          >{m.translate_show_translation()}</button
        >
      {/if}
      <button type="button" class="action" onclick={() => void closeTranslate(tab)}
        >{m.translate_close()}</button
      >
      <div class="language">
        <Select
          label={m.translate_language()}
          {options}
          value={view.target}
          placement="below"
          disabled={view.phase === "working"}
          onchange={retarget}
        />
      </div>
    {/if}
  </div>
{/if}

<style>
  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 2px var(--sidebar-inset) 6px;
    padding: 8px 8px 8px 12px;
    border-radius: var(--radius-row);
    background: var(--color-card);
    box-shadow: var(--row-rim);
    animation: rise var(--motion-base) var(--ease-out) both;
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-caption);
    line-height: 16px;
  }

  .title {
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 500;
    line-height: 18px;
  }

  .detail {
    color: var(--color-muted);
    font-size: var(--text-caption);
    line-height: 16px;
  }

  .language {
    flex: 1 0 100%;
    min-width: 0;
  }

  .action {
    flex: none;
    height: 26px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-inset);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-caption);
    font-weight: 500;
    cursor: default;
  }

  .action:hover {
    background: var(--row-hover);
  }

  @keyframes rise {
    from {
      opacity: 0;
      translate: 0 -4px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .bar {
      animation: none;
    }
  }
</style>
