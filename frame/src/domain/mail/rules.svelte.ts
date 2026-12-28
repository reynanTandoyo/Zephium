import { commands } from "$shared/ipc/bindings";
import type { MailRuleActionV1, MailRuleFieldV1, MailRuleV1 } from "$shared/ipc/bindings";
import { events, type MailListsChanged } from "$shared/ipc/native-events";
import { callMail, READ_TIMEOUT, WRITE_TIMEOUT, type MailFailure } from "./call";

/** Mirrors the bounds `zephium-mail` enforces; Rust refuses anything beyond them. */
export const MAX_RULES = 30;
export const MAX_NEEDLE = 120;

export type RuleDraft = {
  /** Local identity for keyed rendering only; never sent. */
  key: number;
  field: MailRuleFieldV1;
  contains: string;
  action: MailRuleActionV1;
  folder: string;
  /** A switched-off rule stays in the list but never runs. */
  enabled: boolean;
};

export type RuleProblem = "empty" | "too_long" | "no_folder";

/** Why a rule cannot be saved, or null when it can. */
export function ruleProblem(
  rule: Pick<RuleDraft, "contains" | "action" | "folder">,
): RuleProblem | null {
  const text = rule.contains.trim();
  // eslint-disable-next-line no-control-regex
  if (!text || /[\u0000-\u001f\u007f]/u.test(text)) return "empty";
  if (new TextEncoder().encode(rule.contains).length > MAX_NEEDLE) return "too_long";
  if (rule.action === "move" && !rule.folder) return "no_folder";
  return null;
}

/** Runs `run` each time the AI wrote that Mail list; returns how to stop. */
export function onMailList(list: MailListsChanged["list"], run: () => void): () => void {
  let stop: (() => void) | null = null;
  let done = false;
  void Promise.resolve()
    .then(() =>
      events.mailListsChanged.listen((event) => {
        if (event.payload.list === list) run();
      }),
    )
    .then((unlisten) => {
      if (done) unlisten();
      else stop = unlisten;
    })
    // No window to listen on: the list is still read when it is loaded.
    .catch(() => {});
  return () => {
    done = true;
    stop?.();
  };
}

/**
 * Brings a list read again into a draft the person may have changed.
 * `origins` holds, by draft key, the entry each draft was read as (also for
 * drafts the person removed). Without changes of their own the draft becomes
 * the new list. Otherwise their edits, additions and removals stay, untouched
 * entries follow the new list, and entries new to it are put in.
 */
export function mergeList<V extends object>(
  drafts: readonly (V & { key: number })[],
  origins: Map<number, V>,
  theirs: readonly V[],
  id: (value: V) => string,
  same: (a: V, b: V) => boolean,
  nextKey: () => number,
): (V & { key: number })[] {
  const left: (V | null)[] = [...theirs];
  const take = (wanted: string) => {
    const at = left.findIndex((value) => value !== null && id(value) === wanted);
    if (at < 0) return null;
    const found = left[at]!;
    left[at] = null;
    return found;
  };
  const clean =
    drafts.length === origins.size &&
    drafts.every((draft) => {
      const origin = origins.get(draft.key);
      return origin !== undefined && same(draft, origin);
    });
  const next = new Map<number, V>();
  const result: (V & { key: number })[] = [];
  for (const draft of drafts) {
    const origin = origins.get(draft.key);
    const found = take(id(origin ?? draft));
    if (found) next.set(draft.key, found);
    if (origin && same(draft, origin)) {
      // Spacing the person is typing is not a difference, so it is kept.
      if (found) result.push(same(found, draft) ? draft : { ...found, key: draft.key });
    } else result.push(draft);
  }
  // Removed by the person and still stored: stays removed.
  for (const [key, origin] of origins) {
    if (drafts.some((draft) => draft.key === key)) continue;
    const found = take(id(origin));
    if (found) next.set(key, found);
  }
  left.forEach((value, at) => {
    if (value === null) return;
    const key = nextKey();
    next.set(key, value);
    result.splice(Math.min(at, result.length), 0, { ...value, key });
  });
  if (clean) {
    // Also follow a new order.
    const order = [...next.entries()];
    const keys = theirs.map((value) => order.find(([, known]) => known === value)![0]);
    result.sort((a, b) => keys.indexOf(a.key) - keys.indexOf(b.key));
  }
  origins.clear();
  for (const [key, value] of next) origins.set(key, value);
  return result;
}

type RuleValue = Omit<RuleDraft, "key">;

function ruleValue(rule: MailRuleV1): RuleValue {
  return {
    field: rule.field,
    contains: rule.contains,
    action: rule.action,
    folder: rule.folder ?? "",
    enabled: rule.enabled ?? true,
  };
}

/** A rule has no id of its own: two are the same when all they say is. */
function ruleText(rule: RuleValue) {
  return JSON.stringify([rule.field, rule.contains.trim(), rule.action, rule.folder, rule.enabled]);
}

export type RulesState = "idle" | "loading" | "ready" | "failed" | "saving";

/**
 * One account's rules being edited. Rust stores and applies them; this holds
 * the draft until a save is accepted. "Saved" follows the native answer.
 */
export class MailRules {
  account = $state("");
  rules = $state<readonly RuleDraft[]>([]);
  state = $state<RulesState>("idle");
  failure = $state<MailFailure | null>(null);
  saved = $state(false);
  private next = 0;
  private sequence = 0;
  private lifetime = new AbortController();
  private origins = new Map<number, RuleValue>();
  private unlisten: (() => void) | null = null;
  private refreshSequence = 0;
  /** A change arrived while the list was being read or saved. */
  private stale = false;

  get full() {
    return this.rules.length >= MAX_RULES;
  }

  /** Every rule is complete, so the list can be saved. */
  get valid() {
    return this.rules.every((rule) => ruleProblem(rule) === null);
  }

  private draft(rule: MailRuleV1): RuleDraft {
    const key = this.next++;
    const value = ruleValue(rule);
    this.origins.set(key, value);
    return { key, ...value };
  }

  /** Reads the stored rules again into the draft, keeping the person's edits. */
  private async refresh() {
    if (this.state === "loading" || this.state === "saving") {
      this.stale = true;
      return;
    }
    if (this.state !== "ready") return;
    const sequence = this.sequence;
    const refresh = ++this.refreshSequence;
    const outcome = await callMail(
      () => commands.mailRules(this.account),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (sequence !== this.sequence || refresh !== this.refreshSequence) return;
    if (outcome.ok !== true) return;
    // A save began meanwhile: read again once it has settled.
    if ((this.state as RulesState) !== "ready") {
      this.stale = true;
      return;
    }
    this.rules = mergeList(
      this.rules,
      this.origins,
      outcome.value.map(ruleValue),
      ruleText,
      (a, b) => ruleText(a) === ruleText(b),
      () => this.next++,
    );
  }

  private settle() {
    if (!this.stale) return;
    this.stale = false;
    void this.refresh();
  }

  async load(account: string) {
    this.unlisten ??= onMailList("rules", () => void this.refresh());
    this.stale = false;
    const sequence = ++this.sequence;
    this.account = account;
    this.state = "loading";
    this.failure = null;
    this.saved = false;
    this.rules = [];
    this.origins.clear();
    const outcome = await callMail(
      () => commands.mailRules(account),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (sequence !== this.sequence || outcome.ok === "aborted") return;
    if (!outcome.ok) {
      this.state = "failed";
      this.failure = outcome.error;
      return;
    }
    this.rules = outcome.value.map((rule) => this.draft(rule));
    this.state = "ready";
    this.settle();
  }

  add() {
    if (this.full) return;
    this.rules = [
      ...this.rules,
      {
        key: this.next++,
        field: "from",
        contains: "",
        action: "mark_read",
        folder: "",
        enabled: true,
      },
    ];
    this.saved = false;
  }

  update(key: number, patch: Partial<Omit<RuleDraft, "key">>) {
    this.rules = this.rules.map((rule) => {
      if (rule.key !== key) return rule;
      const merged = { ...rule, ...patch };
      return merged.action === "move" ? merged : { ...merged, folder: "" };
    });
    this.saved = false;
  }

  remove(key: number) {
    this.rules = this.rules.filter((rule) => rule.key !== key);
    this.saved = false;
  }

  /** Rules run in list order, so moving one changes what wins. */
  move(key: number, step: -1 | 1) {
    const from = this.rules.findIndex((rule) => rule.key === key);
    const to = from + step;
    if (from < 0 || to < 0 || to >= this.rules.length) return;
    this.rules = this.rules.toSpliced(from, 1).toSpliced(to, 0, this.rules[from]!);
    this.saved = false;
  }

  async save(): Promise<boolean> {
    if (this.state !== "ready" || !this.valid) return false;
    const account = this.account;
    const sequence = this.sequence;
    this.state = "saving";
    this.failure = null;
    const sent = this.rules;
    const wire: MailRuleV1[] = this.rules.map((rule) => ({
      field: rule.field,
      contains: rule.contains.trim(),
      action: rule.action,
      folder: rule.action === "move" ? rule.folder : null,
      enabled: rule.enabled,
    }));
    const outcome = await callMail(
      () => commands.mailSetRules(account, wire),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (sequence !== this.sequence || outcome.ok === "aborted") return false;
    this.state = "ready";
    if (!outcome.ok) {
      this.failure = outcome.error;
      this.settle();
      return false;
    }
    this.origins = new Map(sent.map(({ key, ...value }) => [key, value]));
    this.saved = true;
    this.settle();
    return true;
  }

  dispose() {
    this.unlisten?.();
    this.unlisten = null;
    this.sequence++;
    this.lifetime.abort();
    this.lifetime = new AbortController();
  }
}
