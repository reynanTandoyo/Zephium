<!--
  Messages waiting to be sent later (T-706), soonest first: when, to whom,
  the subject and, for one that could not go out, why. Each can be edited
  (it leaves the schedule and opens in the composer), sent now, or cancelled
  after a confirmation. They go out only while Zephium runs.
-->
<script lang="ts">
  import { formatAddresses, type MailStore } from "$domain/mail";
  import type { MailScheduledV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import { reasonText } from "../lib/text";

  let { store }: { store: MailStore } = $props();

  let confirming = $state<string | null>(null);

  const when = (item: MailScheduledV1) =>
    new Date(item.send_at * 1000).toLocaleString(undefined, {
      dateStyle: "medium",
      timeStyle: "short",
    });
</script>

<div class="scheduled" role="region" aria-label={m.mail_scheduled()}>
  <p class="hint">{m.mail_scheduled_hint()}</p>
  {#if store.scheduled.length === 0}
    <p class="state" role="status">{m.mail_scheduled_empty()}</p>
  {:else}
    <ul>
      {#each store.scheduled as item (item.id)}
        <li aria-label={item.subject || m.mail_no_subject()}>
          <p class="when">{when(item)}</p>
          <p class="subject">{item.subject || m.mail_no_subject()}</p>
          <p class="to">{formatAddresses(item.to)}</p>
          {#if item.failure}
            <p class="failed" role="alert">
              {item.stopped
                ? m.mail_scheduled_stopped({ reason: reasonText(item.failure) })
                : m.mail_scheduled_retrying({ reason: reasonText(item.failure) })}
            </p>
          {/if}
          {#if confirming === item.id}
            <div class="actions" role="group" aria-label={m.mail_scheduled_cancel_confirm()}>
              <span>{m.mail_scheduled_cancel_confirm()}</span>
              <Button
                variant="danger"
                size="compact"
                onclick={() => {
                  confirming = null;
                  void store.cancelScheduled(item.id);
                }}>{m.mail_scheduled_cancel_yes()}</Button
              >
              <Button variant="ghost" size="compact" onclick={() => (confirming = null)}
                >{m.mail_folder_prompt_cancel()}</Button
              >
            </div>
          {:else}
            <div class="actions">
              <Button size="compact" onclick={() => void store.editScheduled(item.id)}
                >{m.mail_scheduled_edit()}</Button
              >
              <Button size="compact" onclick={() => void store.sendScheduledNow(item.id)}
                >{m.mail_undo_send_now()}</Button
              >
              <Button variant="ghost" size="compact" onclick={() => (confirming = item.id)}
                >{m.mail_scheduled_cancel()}</Button
              >
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .scheduled {
    display: grid;
    align-content: start;
    gap: 8px;
    min-height: 0;
    padding: 8px 10px;
    overflow: auto;
  }

  .hint,
  .state {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  ul {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    gap: 4px;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--color-field);
  }

  li p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .when {
    font-weight: 600;
  }

  .to {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .failed {
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-block-size: 28px;
  }
</style>
