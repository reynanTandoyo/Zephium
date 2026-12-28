import * as m from "$shared/i18n/messages";
import type { PageAssistBlockV1 } from "$shared/ipc/bindings";

/** The closed reason codes Rust sends for a failed call; `invalid` reads as `argument`. */
const REASONS: Record<string, () => string> = {
  private: m.ask_tool_reason_private,
  disabled: m.ask_tool_reason_disabled,
  argument: m.ask_tool_reason_argument,
  invalid: m.ask_tool_reason_argument,
  not_found: m.ask_tool_reason_not_found,
  unavailable: m.ask_tool_reason_unavailable,
  too_large: m.ask_tool_reason_too_large,
};

let names = $state.raw<Record<string, () => string> | null>(null);
let loading: Promise<void> | null = null;

/** Loads the names once. When that fails every card reads as "Use a tool". */
export function loadToolNames(): Promise<void> {
  loading ??= import("./tool-names").then(
    (table) => {
      names = table.TOOL_NAMES;
    },
    () => {
      names = {};
    },
  );
  return loading;
}

/**
 * The fixed name of a tool; a name the table does not know reads as "Use a
 * tool". A space that keeps the line's height until the names are loaded.
 */
export function toolName(name: string): string {
  if (names === null) return "\u00a0";
  const text = Object.hasOwn(names, name) ? names[name] : undefined;
  return text ? text() : m.ask_tool_unknown();
}

/** The sentence for a failed call's reason code, or null when there is no known code. */
export function reasonText(code: string | null | undefined): string | null {
  const text = code && Object.hasOwn(REASONS, code) ? REASONS[code] : undefined;
  return text ? text() : null;
}

/**
 * True when block `index` is a failed call and the next block of the same reply
 * is the same tool trying again: the failed card is not drawn.
 */
export function retriedFailure(blocks: PageAssistBlockV1[], index: number): boolean {
  const block = blocks[index];
  const next = blocks[index + 1];
  return (
    block?.kind === "tool" &&
    block.tool.state === "failed" &&
    next?.kind === "tool" &&
    next.tool.name === block.tool.name
  );
}
