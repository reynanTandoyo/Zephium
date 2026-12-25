<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import { tooltip } from "$shared/ui/Tooltip";
  import ZephiumTile from "$shared/ui/ZephiumTile";
  import {
    commands,
    type PageAssistPastV1,
    type PageAssistStatusV1,
    type PageAssistSuggestionV1,
  } from "$shared/ipc/bindings";
  import { preferences } from "$domain/preferences";
  import { availabilityView } from "../lib/faults";
  import { chatAge } from "../lib/format";
  import { siteName, startsFor, suggestionGlyph, suggestionLabel } from "../lib/suggestions";
  import {
    Archive01Icon,
    ArrowRight01Icon,
    Delete02Icon,
    InformationCircleIcon,
  } from "../lib/icons";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import { TwoStep } from "../lib/two-step.svelte";
  import "./assist.css";

  let {
    session,
    status,
    onsuggest,
    onexample,
    onhistory,
    onexit,
    showRecent = true,
  }: {
    session?: AssistSession;
    status: PageAssistStatusV1;
    onsuggest: (suggestion: PageAssistSuggestionV1) => void;
    /** One of the example questions: it goes into the field, ready to send or change. */
    onexample?: (question: string) => void;
    onhistory?: () => void;
    /** Arrow Down past the last start: back to the field. */
    onexit: () => void;
    /** False in Ask in full while History stands beside the chat (T-834). */
    showRecent?: boolean;
  } = $props();

  // Read again whenever Rust reports a change to the chat strip, so a chat that
  // was saved a moment after the panel opened is listed without reopening it.
  $effect(() => {
    void session?.space;
    void session?.tabs;
    void session?.history();
  });

  // Archived chats are only listed under Archived in the full History (T-792).
  const listed = $derived((session?.past ?? []).filter((entry) => !entry.archived));
  const recent = $derived(
    [...listed]
      .sort(
        (a, b) =>
          Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)) ||
          (b.updated_ms ?? 0) - (a.updated_ms ?? 0),
      )
      .slice(0, 5),
  );

  // The ages move on while the list is open.
  let now = $state(Date.now());
  $effect(() => {
    const clock = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(clock);
  });

  const titleOf = (entry: PageAssistPastV1) => entry.title || m.assist_history_untitled();

  /** Delete takes a second press on the same row (shared with the History sheet). */
  const deleting = new TwoStep(".recent-item[data-armed]");
  $effect(() => deleting.watch());

  function remove(entry: PageAssistPastV1) {
    if (deleting.press(entry.id)) void session?.deletePast(entry.id);
  }

  const page = $derived(status.availability === "ready" ? status.page : null);
  const away = $derived(
    status.availability === "ready" ? null : availabilityView(status.availability),
  );
  const starts = $derived(page ? startsFor(status.suggestions) : []);
  // Without a page to begin with, a few questions Ask can answer from what is
  // switched on (T-1225).
  const examples = $derived(
    starts.length > 0 || !onexample || (away && !away.talks)
      ? []
      : [
          ...(preferences.enabled("mail") ? [m.assist_example_mail()] : []),
          ...(preferences.enabled("calendar") ? [m.assist_example_calendar()] : []),
          ...(preferences.enabled("tasks") ? [m.assist_example_tasks()] : []),
          m.assist_example_help(),
        ],
  );
  const greeting = $derived(
    page
      ? m.assist_greeting_page({ site: siteName(page.title, page.host) })
      : away && !away.talks
        ? away.title
        : m.assist_greeting(),
  );

  function onkeydown(event: KeyboardEvent) {
    const rows = [
      ...(event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("[data-start]"),
    ];
    const at = rows.indexOf(document.activeElement as HTMLElement);
    if (at === -1) return;
    const next =
      event.key === "ArrowDown"
        ? at + 1
        : event.key === "ArrowUp"
          ? Math.max(0, at - 1)
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? rows.length - 1
              : null;
    if (next === null) return;
    event.preventDefault();
    if (next >= rows.length) onexit();
    else rows[next]?.focus();
  }
</script>

<div class="start">
  {#if session && showRecent && recent.length > 0}
    <section class="recent" aria-label={m.assist_history()}>
      <div class="recent-head">
        <span class="recent-title">{m.assist_history()}</span>
        <div class="recent-actions">
          {#if listed.length > recent.length && onhistory}
            <button type="button" class="recent-more" onclick={onhistory}>…</button>
          {/if}
          <button
            type="button"
            class="recent-new"
            aria-label={m.assist_new()}
            title={m.assist_new()}
            onclick={() => {
              void session?.newConversation();
              onexit();
            }}>+</button
          >
        </div>
      </div>
      <ul class="recent-list">
        {#each recent as entry (entry.id)}
          {@const age = chatAge(entry.updated_ms, now)}
          {@const armed = deleting.armed === entry.id}
          <li class="recent-item" data-armed={armed || undefined}>
            <button
              type="button"
              class="recent-row"
              onclick={() => void session?.openPast(entry.id)}
            >
              <span class="recent-name">{titleOf(entry)}</span>
              <time
                class="recent-age"
                datetime={age.iso || undefined}
                use:tooltip={{ label: age.full }}>{age.short}</time
              >
            </button>
            <!-- Always there and quiet, so a row never changes its shape (DEC-022). -->
            <span class="row-actions">
              <IconButton
                class="recent-archive"
                icon={Archive01Icon}
                size={14}
                buttonSize={26}
                tip={false}
                label={m.assist_history_archive({ title: titleOf(entry) })}
                onclick={() => void session?.archive(entry.id, true, entry.title)}
              />
              <IconButton
                class="recent-delete"
                icon={Delete02Icon}
                size={14}
                buttonSize={26}
                tip={false}
                label={armed
                  ? m.assist_history_delete_confirm({ title: titleOf(entry) })
                  : m.assist_history_delete({ title: titleOf(entry) })}
                onclick={() => remove(entry)}
              />
            </span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
  <span class="mark"><ZephiumTile size={36} /></span>
  <h3 class="greeting">{greeting}</h3>
  {#if starts.length}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <ul class="starts" aria-label={greeting} {onkeydown}>
      {#each starts as suggestion, index (suggestion)}
        <li class="assist-rise" style:animation-delay="{40 + index * 30}ms">
          <button type="button" class="row" data-start onclick={() => onsuggest(suggestion)}>
            <span class="glyph" aria-hidden="true"
              ><Icon icon={suggestionGlyph(suggestion)} size={16} strokeWidth={1.6} /></span
            >
            <span class="label">{suggestionLabel(suggestion)}</span>
            <span class="go" aria-hidden="true"
              ><Icon icon={ArrowRight01Icon} size={14} strokeWidth={1.8} /></span
            >
          </button>
        </li>
      {/each}
    </ul>
  {:else if away}
    {#if examples.length}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul class="starts" aria-label={greeting} {onkeydown}>
        {#each examples as question, index (question)}
          <li class="assist-rise" style:animation-delay="{40 + index * 30}ms">
            <button type="button" class="row" data-start onclick={() => onexample?.(question)}>
              <span class="label">{question}</span>
              <span class="go" aria-hidden="true"
                ><Icon icon={ArrowRight01Icon} size={14} strokeWidth={1.8} /></span
              >
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if away.talks}
      <p class="aside">
        <Icon icon={InformationCircleIcon} size={14} strokeWidth={1.7} /><span
          ><span class="why">{away.title}.</span> {m.assist_still_ask()}</span
        >
      </p>
    {:else}
      <p class="aside help">{away.help}</p>
      {#if away.fix}{@const fix = away.fix}
        <div class="fix">
          <Button
            size="compact"
            onclick={() => void commands.runCommand(fix.command).catch(() => {})}
            >{fix.label}</Button
          >
        </div>{/if}
    {/if}
  {/if}
</div>

<style>
  /* The start: a calm composition standing on the composer, read top to bottom
     as mark, one line of greeting, and what Zephium can begin with. */
  .start {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    inline-size: 100%;
    min-block-size: 100%;
    padding: 0 2px 8px;
  }

  .recent {
    display: flex;
    flex-direction: column;
    gap: 4px;
    align-self: stretch;
    margin-block-end: auto;
    padding-block-end: 16px;
  }

  .recent-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 2px;
    color: var(--color-faint);
    font-size: var(--text-label);
  }

  .recent-title {
    font-weight: 500;
  }

  .recent-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .recent-new,
  .recent-more {
    display: inline-grid;
    place-items: center;
    inline-size: 22px;
    block-size: 22px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: 14px;
    line-height: 1;
    cursor: pointer;
  }

  .recent-new:hover,
  .recent-more:hover {
    background: var(--color-fill);
    color: var(--color-text);
  }

  .recent-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 -6px;
    padding: 0;
    list-style: none;
  }

  /* One row of one height in every state: the name and age open the chat,
     Archive and Delete stand at its end. */
  .recent-item {
    display: flex;
    align-items: center;
    gap: 2px;
    box-sizing: border-box;
    block-size: 30px;
    padding-inline-end: 2px;
    border-radius: var(--radius-row);
  }

  .recent-item:hover,
  .recent-item:focus-within {
    background: var(--row-active);
  }

  .recent-row {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    box-sizing: border-box;
    min-inline-size: 0;
    block-size: 30px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-label-secondary);
    font: inherit;
    font-size: var(--text-body);
    text-align: start;
    cursor: pointer;
  }

  .recent-row:focus-visible {
    color: var(--color-text);
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .recent-item:hover .recent-row {
    color: var(--color-text);
  }

  .row-actions {
    display: flex;
    flex: none;
    align-items: center;
  }

  /* Quiet until the row or the button is reached; an armed delete is red. */
  .row-actions :global(.icon-button) {
    color: var(--color-faint);
  }

  .row-actions :global(.icon-button:hover),
  .row-actions :global(.icon-button:focus-visible) {
    color: var(--color-text);
  }

  .recent-item[data-armed] :global(.recent-delete) {
    color: var(--color-danger);
  }

  .recent-name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .recent-age {
    flex: none;
    color: var(--color-faint);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
  }

  .mark {
    display: block;
    inline-size: 36px;
    block-size: 36px;
    margin-block: auto 14px;
  }

  .greeting {
    margin: 0;
    color: var(--color-text);
    font-size: 20px;
    font-weight: 600;
    letter-spacing: -0.022em;
    line-height: 26px;
    text-wrap: balance;
  }

  .starts {
    display: flex;
    flex-direction: column;
    gap: 2px;
    align-self: stretch;
    margin: 16px -8px 0;
    padding: 0;
    list-style: none;
  }

  .row {
    --shine-radius: var(--radius-row);

    display: flex;
    align-items: center;
    gap: 11px;
    box-sizing: border-box;
    inline-size: 100%;
    block-size: 36px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-label-secondary);
    font: inherit;
    font-size: 13.5px;
    font-weight: 500;
    letter-spacing: -0.004em;
    text-align: start;
    cursor: default;
    transition:
      background-color var(--motion-fast) var(--ease-out),
      box-shadow var(--motion-fast) var(--ease-out),
      color var(--motion-fast) var(--ease-out),
      scale var(--motion-base) var(--ease-spring);
  }

  .glyph {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--color-muted);
    transition: color var(--motion-fast) var(--ease-out);
  }

  .label {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .go {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--color-faint);
    opacity: 0;
    translate: -4px 0;
    transition:
      opacity var(--motion-fast) var(--ease-out),
      translate var(--motion-base) var(--ease-out);
  }

  .row:is(:hover, :focus-visible) {
    background: var(--row-active);
    box-shadow: var(--shine-top);
    color: var(--color-text);
  }

  .row:is(:hover, :focus-visible) .glyph {
    color: var(--color-text);
  }

  .row:is(:hover, :focus-visible) .go {
    opacity: 1;
    translate: 0 0;
  }

  .row:active {
    background: var(--row-pressed);
    scale: 0.985;
    transition-duration: var(--motion-instant);
  }

  .row:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .aside {
    display: flex;
    gap: 7px;
    margin: 10px 0 0;
    color: var(--color-muted);
    font-size: 13px;
    line-height: 19px;
    text-wrap: pretty;
  }

  .aside > :global(svg) {
    flex: none;
    margin-block-start: 2.5px;
    color: var(--color-faint);
  }

  .why {
    color: var(--color-label-secondary);
  }

  .help {
    margin-block-start: 8px;
  }

  .fix {
    margin-block-start: 14px;
  }

  @media (prefers-reduced-motion: reduce) {
    .row,
    .go {
      transition: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) :is(.row, .go) {
    transition: none;
  }
</style>
