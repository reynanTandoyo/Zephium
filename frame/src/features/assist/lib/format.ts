import { formatDate, formatDateTime, formatDayMonth } from "$domain/time";
import * as m from "$shared/i18n/messages";
import { getLocale } from "$shared/i18n/runtime";
import type {
  PageAssistCostV1,
  PageAssistStepReasonV1,
  WorkConfirmCategoryV1,
} from "$shared/ipc/bindings";

/** What a reply cost, as its footer's tooltip says it. */
export function costLine(cost: PageAssistCostV1): string {
  if (cost.kind === "local") return m.assist_cost_local({ model: cost.model });
  if (cost.kind === "byok")
    return cost.usd === null
      ? m.assist_cost_confirming({ model: cost.model })
      : m.assist_cost_own({ model: cost.model, amount: `$${cost.usd}`, provider: cost.provider });
  // A stored hosted cost carries credits that no longer mean anything.
  return m.assist_cost_confirming({ model: cost.model });
}

const QUOTED = /[“"]([^”"]*)[”"]/gu;

/** The control a step names, excluding a cross-site fill's value and source sites. */
export function controlOf(label: string): string {
  const destination = /^"(?:\\.|[^"\\])*" → ([^\n]*)\n/u.exec(label)?.[1] ?? label;
  return [...destination.matchAll(QUOTED)].findLast((match) => match[1])?.[1] ?? destination;
}

/** A step's words, with what it quotes (a control, a value) apart from the verb around it. */
export function labelParts(label: string): { text: string; named: boolean }[] {
  const parts: { text: string; named: boolean }[] = [];
  let at = 0;
  for (const match of label.matchAll(QUOTED)) {
    if (match.index > at) parts.push({ text: label.slice(at, match.index), named: false });
    if (match[1]) parts.push({ text: match[1], named: true });
    at = match.index + match[0].length;
  }
  if (at < label.length) parts.push({ text: label.slice(at), named: false });
  return parts;
}

/** Why a step failed, as the person can act on it. */
export function stepReason(reason: PageAssistStepReasonV1 | null): string {
  switch (reason) {
    case "refused":
      return m.assist_step_refused();
    case "unsuitable":
      return m.assist_step_unsuitable();
    case "page_changed":
      return m.assist_step_page_changed();
    case "no_effect":
      return m.assist_step_no_effect();
    default:
      return m.assist_step_failed();
  }
}

const plurals = new Map<string, Intl.PluralRules>();
/** One or many, as the language counts. */
export function isOne(count: number): boolean {
  const locale = getLocale();
  let rules = plurals.get(locale);
  if (!rules) plurals.set(locale, (rules = new Intl.PluralRules(locale)));
  return rules.select(count) === "one";
}

/** One quiet line on what confirming does, from Rust's category. */
export function consequence(category: WorkConfirmCategoryV1 | null, site: string | null): string {
  const args = { site: site ?? m.assist_this_page() };
  switch (category) {
    case "communication":
      return m.assist_consequence_communication(args);
    case "purchase":
      return m.assist_consequence_purchase(args);
    case "destructive":
      return m.assist_consequence_destructive(args);
    case "save":
      return m.assist_consequence_save(args);
    case "edit":
      return m.assist_consequence_edit(args);
    case "type":
      return m.assist_consequence_type(args);
    default:
      return m.assist_consequence_other(args);
  }
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const WEEK = 7 * DAY;

/**
 * How old a chat is, as both chat lists write it (T-792): "now" under a
 * minute, then "15m", "8h", "2d", "3w" in the interface language's own unit
 * letters, and from four weeks on the day and month in the chosen date order
 * (DEC-072), with the year when it was another year. `full` is the date and
 * time for the tooltip, `iso` the machine-readable time. A missing time, or
 * one that is not a date, gives empty strings.
 */
export function chatAge(
  then: number | null | undefined,
  now = Date.now(),
): { short: string; full: string; iso: string } {
  if (then === null || then === undefined) return { short: "", full: "", iso: "" };
  const at = new Date(then);
  if (!Number.isFinite(at.getTime()) || !Number.isFinite(now))
    return { short: "", full: "", iso: "" };
  const full = formatDateTime(at);
  // A clock that went back reads as just now, never as a negative age.
  const since = Math.max(0, now - then);
  const count = (unit: number) => Math.floor(since / unit);
  const short =
    since < MINUTE
      ? m.assist_history_now()
      : since < HOUR
        ? m.assist_age_minutes({ count: count(MINUTE) })
        : since < DAY
          ? m.assist_age_hours({ count: count(HOUR) })
          : since < WEEK
            ? m.assist_age_days({ count: count(DAY) })
            : since < 4 * WEEK
              ? m.assist_age_weeks({ count: count(WEEK) })
              : at.getFullYear() === new Date(now).getFullYear()
                ? formatDayMonth(at)
                : formatDate(at);
  return { short, full, iso: at.toISOString() };
}
