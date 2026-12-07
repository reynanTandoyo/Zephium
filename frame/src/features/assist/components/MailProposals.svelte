<script lang="ts">
  import { calendar } from "$domain/calendar";
  import { taskSession } from "$domain/resources";
  import { surface } from "$domain/surface";
  import * as m from "$shared/i18n/messages";
  import { commands, type MailRefV1 } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";

  let {
    text,
    profile,
    mode = "extract",
    mailRefs = [],
  }: {
    text: string;
    profile: string;
    mode?: "extract" | "suggest";
    mailRefs?: readonly MailRefV1[];
  } = $props();

  type ProposedTask = { title: string; deadline?: string | null };
  type ProposedEvent = { title: string; start: string; end: string; location: string };
  type ProposedRule = { field: string; value: string; folder: string };
  type ParsedProposals = {
    tasks: ProposedTask[];
    events: ProposedEvent[];
    folder: string | null;
    rule: ProposedRule | null;
  };

  function parseProposals(raw: string): ParsedProposals {
    const trimmed = raw.trim();
    const fence = /```(?:json)?\s*([\s\S]*?)```/i.exec(trimmed);
    const candidate = (fence?.[1] ?? trimmed).trim();
    const startIdx = candidate.indexOf("{");
    const endIdx = candidate.lastIndexOf("}");
    if (startIdx >= 0 && endIdx > startIdx) {
      try {
        const parsed = JSON.parse(candidate.slice(startIdx, endIdx + 1)) as {
          tasks?: Array<{ title?: unknown; deadline?: unknown }>;
          events?: Array<{
            title?: unknown;
            summary?: unknown;
            start?: unknown;
            end?: unknown;
            location?: unknown;
          }>;
          folder?: unknown;
          rule?: { field?: unknown; value?: unknown; folder?: unknown } | null;
        };
        const tasks: ProposedTask[] = (Array.isArray(parsed.tasks) ? parsed.tasks : [])
          .slice(0, 10)
          .filter(
            (t): t is { title: string; deadline?: unknown } =>
              typeof t?.title === "string" && !!t.title.trim(),
          )
          .map((t) => ({
            title: t.title.trim().slice(0, 200),
            deadline: typeof t.deadline === "string" ? t.deadline.trim() : null,
          }));
        const events: ProposedEvent[] = (Array.isArray(parsed.events) ? parsed.events : [])
          .slice(0, 10)
          .filter((e) => {
            const name = typeof e?.title === "string" ? e.title : e?.summary;
            return typeof name === "string" && !!name.trim();
          })
          .map((e) => {
            const title = (typeof e.title === "string" ? e.title : String(e.summary))
              .trim()
              .slice(0, 200);
            const start = typeof e.start === "string" && e.start.trim() ? e.start.trim() : "";
            const end = typeof e.end === "string" && e.end.trim() ? e.end.trim() : start;
            const location = typeof e.location === "string" ? e.location.trim().slice(0, 200) : "";
            return { title, start, end, location };
          });
        const folder =
          typeof parsed.folder === "string" && parsed.folder.trim()
            ? parsed.folder.trim().slice(0, 200)
            : null;
        const ruleRaw = parsed.rule;
        const rule =
          ruleRaw &&
          typeof ruleRaw === "object" &&
          typeof ruleRaw.value === "string" &&
          ruleRaw.value.trim()
            ? {
                field:
                  typeof ruleRaw.field === "string" && ruleRaw.field.trim()
                    ? ruleRaw.field.trim().slice(0, 40)
                    : "from",
                value: ruleRaw.value.trim().slice(0, 200),
                folder:
                  typeof ruleRaw.folder === "string" && ruleRaw.folder.trim()
                    ? ruleRaw.folder.trim().slice(0, 200)
                    : (folder ?? ""),
              }
            : null;
        return { tasks, events, folder, rule };
      } catch {
        // Ignore malformed JSON: mail text is untrusted data.
      }
    }
    return { tasks: [], events: [], folder: null, rule: null };
  }

  const proposals = $derived(parseProposals(text));
  let addedTasks = $state<Record<number, boolean>>({});
  let addedEvents = $state<Record<number, boolean>>({});
  let movedFolder = $state(false);
  let openedRuleEditor = $state(false);

  async function addTask(index: number, task: ProposedTask) {
    if (addedTasks[index]) return;
    const tasks = taskSession(profile, "assist");
    const id = await tasks.create({
      title: task.title,
      deadline: task.deadline ?? null,
    });
    if (id !== null) {
      addedTasks = { ...addedTasks, [index]: true };
    }
  }

  async function addEvent(index: number, event: ProposedEvent) {
    if (addedEvents[index]) return;
    const writable = calendar.calendars().find((c) => !c.read_only);
    if (!writable || !event.start) {
      await surface.open("calendar");
      addedEvents = { ...addedEvents, [index]: true };
      return;
    }
    const created = await calendar.createEvent(writable.id, {
      summary: event.title,
      description: "",
      location: event.location,
      start: event.start,
      end: event.end || event.start,
      all_day: !event.start.includes("T"),
      tzid: null,
      rrule: null,
      reminders: [],
      url: null,
    });
    if (created) {
      addedEvents = { ...addedEvents, [index]: true };
    }
  }

  async function moveMessage(folder: string) {
    if (movedFolder || !mailRefs.length) return;
    const grouped: Record<string, { account: string; folder: string; uids: number[] }> = {};
    for (const ref of mailRefs) {
      if (ref.folder === folder) continue;
      const key = `${ref.account}\0${ref.folder}`;
      const existing = grouped[key];
      if (existing) existing.uids.push(ref.uid);
      else grouped[key] = { account: ref.account, folder: ref.folder, uids: [ref.uid] };
    }
    let ok = true;
    for (const group of Object.values(grouped)) {
      const res = await commands.mailMove(group.account, group.folder, group.uids, folder);
      if (!res) ok = false;
    }
    if (ok) movedFolder = true;
  }

  async function openRuleEditor() {
    if (openedRuleEditor) return;
    await surface.open("settings");
    openedRuleEditor = true;
  }
</script>

{#if mode === "extract" ? proposals.tasks.length > 0 || proposals.events.length > 0 : !!proposals.folder || !!proposals.rule}
  <section class="proposals" data-mail-proposals>
    {#if mode === "extract"}
      {#each proposals.tasks as task, i (`task:${i}:${task.title}`)}
        <div class="proposal-row" data-proposal-task={i}>
          <span class="proposal-title">{task.title}</span>
          <Button
            variant="ghost"
            size="compact"
            disabled={!!addedTasks[i]}
            onclick={() => void addTask(i, task)}
          >
            {addedTasks[i] ? m.assist_mail_task_added() : m.assist_mail_add_task()}
          </Button>
        </div>
      {/each}
      {#each proposals.events as ev, i (`event:${i}:${ev.title}`)}
        <div class="proposal-row" data-proposal-event={i}>
          <span class="proposal-title">{ev.title}{ev.start ? ` (${ev.start})` : ""}</span>
          <Button
            variant="ghost"
            size="compact"
            disabled={!!addedEvents[i]}
            onclick={() => void addEvent(i, ev)}
          >
            {addedEvents[i] ? m.assist_mail_event_added() : m.assist_mail_add_event()}
          </Button>
        </div>
      {/each}
    {:else}
      {#if proposals.folder}
        <div class="proposal-row" data-proposal-folder>
          <span class="proposal-title"
            >{m.assist_mail_suggested_folder({ folder: proposals.folder })}</span
          >
          <Button
            variant="ghost"
            size="compact"
            disabled={movedFolder || !mailRefs.length}
            onclick={() => void moveMessage(proposals.folder!)}
          >
            {movedFolder ? m.assist_mail_moved_message() : m.assist_mail_move_message()}
          </Button>
        </div>
      {/if}
      {#if proposals.rule}
        <div class="proposal-row" data-proposal-rule>
          <span class="proposal-title"
            >{m.assist_mail_suggested_rule({
              field: proposals.rule.field,
              value: proposals.rule.value,
            })}</span
          >
          <Button variant="ghost" size="compact" onclick={() => void openRuleEditor()}>
            {m.assist_mail_open_rule_editor()}
          </Button>
        </div>
      {/if}
    {/if}
  </section>
{/if}

<style>
  .proposals {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border: 1px solid var(--color-separator);
    border-radius: var(--radius-inset);
    background: var(--color-field);
  }

  .proposal-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-inline-size: 0;
  }

  .proposal-title {
    flex: 1 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    color: var(--color-label-primary);
  }
</style>
