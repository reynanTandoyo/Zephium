import type { PageAssistChangedV1, PageAssistTabV1 } from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";

/**
 * The chat tabs as Rust last reported them. Rust sends the whole strip each
 * time, and the strip is the only event that says whether an answer runs or
 * waits, so it is read alone.
 */
let tabs = $state.raw<readonly PageAssistTabV1[]>([]);
/** A chat answered or waited, none does now, and the person has not seen it. */
let finished = $state(false);
/** Whether the last strip had a chat that answered or waited. Only the next strip reads it. */
let busyBefore = false;

function receive(event: PageAssistChangedV1) {
  const kind = event.kind;
  // The conversation changed shape: nothing is known until Rust reports the strip again.
  if (kind.type === "invalidated") {
    tabs = [];
    finished = false;
    busyBefore = false;
    return;
  }
  if (kind.type !== "tabs") return;
  const busy = kind.tabs.some((tab) => tab.running || tab.waiting);
  if (busyBefore && !busy) finished = true;
  busyBefore = busy;
  tabs = kind.tabs;
}

/**
 * Whether the AI works, waits or is done, across the profile's chats, so the
 * interface can show it while the Ask Zephium panel is closed. Rust runs the
 * answers; this only follows what Rust reports. Nothing is saved.
 */
export const askStatus = {
  /** Listens to Rust's chat strip from now on; the returned function stops listening. */
  start(): Promise<() => void> {
    return events.pageAssistChanged.listen(({ payload }) => receive(payload));
  },
  /**
   * "waiting" when a chat waits for the person, else "running" when a chat
   * answers, else "done" when a chat answered or waited and none does now and
   * the person has not seen it, else null.
   */
  state(): "waiting" | "running" | "done" | null {
    if (tabs.some((tab) => tab.waiting)) return "waiting";
    if (tabs.some((tab) => tab.running)) return "running";
    return finished ? "done" : null;
  },
  /** The person has seen how the last answer ended, so "done" goes. */
  seen() {
    finished = false;
  },
};
