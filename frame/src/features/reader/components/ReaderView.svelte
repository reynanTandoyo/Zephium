<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { tabs } from "$domain/tabs";
  import type { ReaderBlockV1 } from "$shared/ipc/bindings";
  import { ArrowLeft01Icon, PauseIcon, PlayIcon, StopIcon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import {
    closeReader,
    followReaderTab,
    readerState,
    speechRequestDone,
    updateReaderPrefs,
    type ReaderFont,
    type ReaderSize,
    type ReaderTheme,
    type ReaderWidth,
  } from "$session/reader.svelte";

  let article = $derived(readerState.article());
  let loading = $derived(readerState.loading());
  let error = $derived(readerState.error());
  let prefs = $derived(readerState.prefs());

  /** A link opens in the reader's own tab, as it does on the page; the reader closes with it. */
  function openLink(href: string) {
    const tab = article?.tab;
    if (tab) tabs.navigate(tab, href);
  }

  // When the reader's tab goes to another document, the reader closes.
  $effect(() => {
    const tab = tabs.activeId();
    const url = tabs.activeTab()?.url;
    untrack(() => followReaderTab(tab, url));
  });

  const FONTS: { id: ReaderFont; label: () => string }[] = [
    { id: "sans", label: () => m.boost_font_sans() },
    { id: "serif", label: () => m.boost_font_serif() },
    { id: "mono", label: () => m.boost_font_mono() },
  ];

  const SIZES: ReaderSize[] = ["sm", "md", "lg", "xl"];

  const WIDTHS: { id: ReaderWidth; label: () => string }[] = [
    { id: "narrow", label: () => m.reader_width_narrow() },
    { id: "medium", label: () => m.reader_width_medium() },
    { id: "wide", label: () => m.reader_width_wide() },
  ];

  const THEMES: { id: ReaderTheme; label: () => string }[] = [
    { id: "auto", label: () => m.reader_theme_auto() },
    { id: "light", label: () => m.reader_theme_light() },
    { id: "sepia", label: () => m.reader_theme_sepia() },
    { id: "dark", label: () => m.reader_theme_dark() },
  ];

  let speechSupported = $derived(
    typeof window !== "undefined" &&
      "speechSynthesis" in window &&
      typeof SpeechSynthesisUtterance !== "undefined",
  );
  let speaking = $state<"idle" | "playing" | "paused">("idle");

  let readingMinutes = $derived(article ? Math.max(1, Math.round(article.word_count / 220)) : 0);

  /** The engine refuses a very long text to speak, so an article goes in parts. */
  const SPOKEN_PART_CHARS = 4_000;

  function spokenParts(): string[] {
    if (!article) return [];
    const parts: string[] = [];
    for (const text of [article.title, ...article.blocks.map((block) => block.text)]) {
      if (!text) continue;
      const last = parts[parts.length - 1];
      if (last !== undefined && last.length + text.length < SPOKEN_PART_CHARS)
        parts[parts.length - 1] = `${last}. ${text}`;
      else parts.push(text);
    }
    return parts;
  }

  function startOrResumeSpeech() {
    if (!speechSupported || !article) return;
    const synth = window.speechSynthesis;
    if (speaking === "paused") {
      synth.resume();
      speaking = "playing";
      return;
    }
    synth.cancel();
    const parts = spokenParts();
    if (parts.length === 0) return;
    speaking = "playing";
    parts.forEach((part, at) => {
      const utterance = new SpeechSynthesisUtterance(part);
      if (at === parts.length - 1) utterance.onend = () => (speaking = "idle");
      utterance.onerror = () => (speaking = "idle");
      synth.speak(utterance);
    });
  }

  function pauseSpeech() {
    if (!speechSupported || speaking !== "playing") return;
    window.speechSynthesis.pause();
    speaking = "paused";
  }

  function stopSpeech() {
    if (speechSupported) {
      window.speechSynthesis.cancel();
    }
    speaking = "idle";
  }

  // A command does what the buttons do, once the article is there.
  $effect(() => {
    const request = readerState.speech();
    if (!request || (request === "toggle" && loading)) return;
    untrack(() => {
      speechRequestDone();
      if (request === "stop") stopSpeech();
      else if (speaking === "playing") pauseSpeech();
      else startOrResumeSpeech();
    });
  });

  function stepSize(delta: -1 | 1) {
    const idx = SIZES.indexOf(prefs.size);
    const next = SIZES[Math.min(SIZES.length - 1, Math.max(0, idx + delta))];
    if (next && next !== prefs.size) updateReaderPrefs({ size: next });
  }

  function handleBack() {
    stopSpeech();
    closeReader();
  }

  onDestroy(() => {
    stopSpeech();
  });
</script>

{#snippet words(block: ReaderBlockV1)}{#each block.runs as run, at (at)}{#if run.href}{@const href =
        run.href}<button
        type="button"
        class="link"
        role="link"
        title={href}
        onclick={() => openLink(href)}>{run.text}</button
      >{:else}{run.text}{/if}{:else}{block.text}{/each}{/snippet}

{#snippet picturesAt(
  count: number,
  last = false,
)}{#each article?.pictures ?? [] as picture, at (at)}{#if picture.after === count || (last && picture.after > count)}<figure
      >
        <img
          src={picture.data_url}
          alt={picture.alt}
          width={picture.width}
          height={picture.height}
        />{#if picture.caption}<figcaption>{picture.caption}</figcaption>{/if}
      </figure>{/if}{/each}{/snippet}

<section
  class="reader-root"
  data-theme={prefs.theme}
  data-font={prefs.font}
  data-size={prefs.size}
  data-width={prefs.width}
  aria-label={m.reader_title()}
>
  <header class="toolbar">
    <Button size="compact" onclick={handleBack}>
      <Icon icon={ArrowLeft01Icon} size={14} />
      {m.reader_back()}
    </Button>

    <div class="toolbar-group" role="group" aria-label={m.boost_font()}>
      {#each FONTS as f (f.id)}
        <button
          type="button"
          class="pill"
          class:active={prefs.font === f.id}
          aria-pressed={prefs.font === f.id}
          onclick={() => updateReaderPrefs({ font: f.id })}
        >
          {f.label()}
        </button>
      {/each}
    </div>

    <div class="toolbar-group" role="group" aria-label={m.boost_text_size()}>
      <button
        type="button"
        class="pill"
        aria-label={m.reader_size_smaller()}
        disabled={prefs.size === SIZES[0]}
        onclick={() => stepSize(-1)}
      >
        A-
      </button>
      <button
        type="button"
        class="pill"
        aria-label={m.reader_size_larger()}
        disabled={prefs.size === SIZES[SIZES.length - 1]}
        onclick={() => stepSize(1)}
      >
        A+
      </button>
    </div>

    <div class="toolbar-group" role="group" aria-label={m.reader_width()}>
      {#each WIDTHS as w (w.id)}
        <button
          type="button"
          class="pill"
          class:active={prefs.width === w.id}
          aria-pressed={prefs.width === w.id}
          onclick={() => updateReaderPrefs({ width: w.id })}
        >
          {w.label()}
        </button>
      {/each}
    </div>

    <div class="toolbar-group" role="group" aria-label={m.reader_theme()}>
      {#each THEMES as t (t.id)}
        <button
          type="button"
          class="pill"
          class:active={prefs.theme === t.id}
          aria-pressed={prefs.theme === t.id}
          onclick={() => updateReaderPrefs({ theme: t.id })}
        >
          {t.label()}
        </button>
      {/each}
    </div>

    {#if speechSupported}
      <div class="toolbar-group" role="group" aria-label={m.reader_read_aloud()}>
        {#if speaking === "playing"}
          <IconButton
            icon={PauseIcon}
            size={14}
            buttonSize={26}
            label={m.reader_pause()}
            onclick={pauseSpeech}
          />
        {:else}
          <IconButton
            icon={PlayIcon}
            size={14}
            buttonSize={26}
            label={m.reader_read_aloud()}
            disabled={!article || article.blocks.length === 0}
            onclick={startOrResumeSpeech}
          />
        {/if}
        {#if speaking !== "idle"}
          <IconButton
            icon={StopIcon}
            size={14}
            buttonSize={26}
            label={m.reader_stop()}
            onclick={stopSpeech}
          />
        {/if}
      </div>
    {/if}
  </header>

  <div class="scroll-area">
    <article class="article">
      {#if loading}
        <p class="status" role="status">{m.surface_loading()}</p>
      {:else if error}
        <p class="status" role="alert">{m.reader_extract_failed()}</p>
      {:else if !article || article.blocks.length === 0}
        <p class="status" role="status">{m.reader_empty()}</p>
      {:else}
        {#if article.title}
          <h1 class="doc-title">{article.title}</h1>
        {/if}
        <div class="meta">
          {#if article.site}<span>{article.site}</span>{/if}
          {#if readingMinutes > 0}
            <span>{m.reader_reading_time({ minutes: readingMinutes })}</span>
          {/if}
        </div>
        <div class="body">
          {#each article.blocks as block, idx (idx)}
            {@render picturesAt(idx)}
            {#if block.kind === "heading"}
              {#if block.level <= 2}
                <h2>{@render words(block)}</h2>
              {:else if block.level === 3}
                <h3>{@render words(block)}</h3>
              {:else}
                <h4>{@render words(block)}</h4>
              {/if}
            {:else if block.kind === "list_item"}
              <p class="entry">• {@render words(block)}</p>
            {:else if block.kind === "quote"}
              <blockquote>{@render words(block)}</blockquote>
            {:else}
              <p>{@render words(block)}</p>
            {/if}
          {/each}
          {@render picturesAt(article.blocks.length, true)}
          {#if article.cut}<p class="status">{m.reader_cut()}</p>{/if}
        </div>
      {/if}
    </article>
  </div>
</section>

<style>
  .reader-root {
    --reader-bg: var(--color-surface);
    --reader-fg: var(--color-text);
    --reader-muted: var(--color-muted);
    --reader-border: var(--color-border-subtle);
    --reader-font: georgia, "Times New Roman", serif;
    --reader-size: 18px;
    --reader-max: 68ch;

    display: flex;
    flex-direction: column;
    block-size: 100%;
    inline-size: 100%;
    background: var(--reader-bg);
    color: var(--reader-fg);
    overflow: hidden;
  }

  .reader-root[data-theme="light"] {
    --reader-bg: var(--reader-light-bg);
    --reader-fg: var(--reader-light-fg);
    --reader-muted: var(--reader-light-muted);
    --reader-border: var(--reader-light-border);
  }

  .reader-root[data-theme="sepia"] {
    --reader-bg: var(--reader-sepia-bg);
    --reader-fg: var(--reader-sepia-fg);
    --reader-muted: var(--reader-sepia-muted);
    --reader-border: var(--reader-sepia-border);
  }

  .reader-root[data-theme="dark"] {
    --reader-bg: var(--reader-dark-bg);
    --reader-fg: var(--reader-dark-fg);
    --reader-muted: var(--reader-dark-muted);
    --reader-border: var(--reader-dark-border);
  }

  .reader-root[data-font="sans"] {
    --reader-font: system-ui, -apple-system, "Segoe UI", roboto, sans-serif;
  }

  .reader-root[data-font="serif"] {
    --reader-font: georgia, "Times New Roman", serif;
  }

  .reader-root[data-font="mono"] {
    --reader-font: ui-monospace, "Cascadia Mono", consolas, monospace;
  }

  .reader-root[data-size="sm"] {
    --reader-size: 15px;
  }

  .reader-root[data-size="md"] {
    --reader-size: 18px;
  }

  .reader-root[data-size="lg"] {
    --reader-size: 21px;
  }

  .reader-root[data-size="xl"] {
    --reader-size: 24px;
  }

  .reader-root[data-width="narrow"] {
    --reader-max: 52ch;
  }

  .reader-root[data-width="medium"] {
    --reader-max: 68ch;
  }

  .reader-root[data-width="wide"] {
    --reader-max: 86ch;
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 16px;
    border-block-end: 1px solid var(--reader-border);
    flex-shrink: 0;
  }

  .toolbar-group {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .pill {
    border: 1px solid var(--reader-border);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--reader-fg);
    font: inherit;
    font-size: var(--text-label);
    padding: 3px 8px;
    cursor: pointer;
  }

  .pill.active {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-surface);
  }

  .pill:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .pill:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }

  .pill:hover:not(:disabled) {
    background: var(--row-active);
  }

  .scroll-area {
    flex: 1;
    overflow-y: auto;
    padding: 32px 24px 64px;
  }

  .article {
    max-inline-size: var(--reader-max);
    margin-inline: auto;
    font-family: var(--reader-font);
    font-size: var(--reader-size);
    line-height: 1.7;
  }

  .doc-title {
    margin: 0 0 8px;
    font-size: 1.75em;
    line-height: 1.25;
    font-weight: 650;
  }

  .meta {
    display: flex;
    gap: 12px;
    margin-block-end: 24px;
    font-family:
      system-ui,
      -apple-system,
      "Segoe UI",
      sans-serif;
    font-size: var(--text-label);
    color: var(--reader-muted);
  }

  .body :global(h2),
  .body :global(h3),
  .body :global(h4) {
    margin: 1.5em 0 0.5em;
    line-height: 1.3;
    font-weight: 650;
  }

  .body :global(h2) {
    font-size: 1.4em;
  }

  .body :global(h3) {
    font-size: 1.18em;
  }

  .body :global(h4) {
    font-size: 1em;
  }

  .link {
    display: inline;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    text-decoration: underline;
    text-decoration-color: var(--reader-muted);
    text-underline-offset: 0.18em;
    cursor: pointer;
  }

  .link:hover {
    text-decoration-color: currentcolor;
  }

  .link:focus-visible {
    border-radius: var(--radius-control-compact);
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  .body p {
    margin: 0 0 1em;
  }

  /* Not "list-item": that is a ready-made utility class with its own bullet. */
  .body .entry {
    padding-inline-start: 1em;
  }

  .body blockquote {
    margin: 1em 0;
    padding-inline-start: 1em;
    border-inline-start: 3px solid var(--reader-border);
    color: var(--reader-muted);
  }

  .body figure {
    margin: 1.5em 0;
  }

  .body img {
    display: block;
    max-inline-size: 100%;
    block-size: auto;
    margin-inline: auto;
    border-radius: var(--radius-inset);
  }

  .body figcaption {
    margin-block-start: 0.5em;
    color: var(--reader-muted);
    font-size: 0.8em;
    line-height: 1.45;
    text-align: center;
  }

  .status {
    color: var(--reader-muted);
    font-family:
      system-ui,
      -apple-system,
      "Segoe UI",
      sans-serif;
    font-size: var(--text-body);
  }
</style>
