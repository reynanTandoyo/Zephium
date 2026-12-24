import { commands } from "$shared/ipc/bindings";
import type { McpServerApprovalV1 } from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";
import { observe } from "$shared/lib/observe";

const TIMEOUT = 9000;
const TICK = 1000;

/**
 * The calls of outside AI apps that wait for the person. Rust owns the list and
 * the deadline; this only shows the list and posts the answer. Each window that
 * shows a card holds its own instance.
 */
export class McpApprovals {
  list = $state.raw<McpServerApprovalV1[]>([]);
  /** The id of the answer on its way, or null. */
  deciding = $state<string | null>(null);
  private now = $state(0);
  private receivedAt = $state(0);
  private revision = 0;
  private generation = 0;
  private active = false;
  private timer: ReturnType<typeof setInterval> | null = null;
  private unsubscribe: (() => void) | null = null;
  private lifetime = new AbortController();

  /** The card to show: the first one waiting. */
  get current(): McpServerApprovalV1 | null {
    return this.list[0] ?? null;
  }

  get waiting() {
    return this.list.length;
  }

  /** Countdown text only. Rust refuses the request when its time is up. */
  get secondsLeft() {
    const current = this.current;
    if (!current) return 0;
    return Math.max(0, Math.ceil((current.expires_in_ms - (this.now - this.receivedAt)) / 1000));
  }

  /** Subscribe before the first read: a change in between is never lost. */
  async start() {
    if (this.active) return;
    this.active = true;
    const generation = ++this.generation;
    this.lifetime = new AbortController();
    const unsubscribe = await events.mcpServerApprovals.listen((event) => {
      this.adopt(event.payload);
    });
    if (generation !== this.generation) {
      unsubscribe();
      return;
    }
    this.unsubscribe = unsubscribe;
    const revision = this.revision;
    const response = await observe(
      Promise.resolve().then(() => commands.mcpServerApprovals()),
      TIMEOUT,
      this.lifetime.signal,
    );
    // A list announced meanwhile is newer than this answer.
    if (generation !== this.generation || revision !== this.revision) return;
    if (response.state === "received") this.adopt(response.value);
  }

  stop() {
    this.active = false;
    this.generation++;
    this.lifetime.abort();
    this.unsubscribe?.();
    this.unsubscribe = null;
    this.deciding = null;
    this.adopt([]);
  }

  /** Posts the answer once. The card leaves only when Rust sends the new list. */
  async decide(id: string, approve: boolean) {
    if (this.deciding !== null) return false;
    this.deciding = id;
    const generation = this.generation;
    const response = await observe(
      Promise.resolve().then(() => commands.mcpServerDecide({ id, approve })),
      TIMEOUT,
      this.lifetime.signal,
    );
    if (generation !== this.generation) return false;
    this.deciding = null;
    return response.state === "received" && response.value;
  }

  private adopt(list: McpServerApprovalV1[]) {
    this.revision++;
    this.list = list;
    this.receivedAt = this.now = Date.now();
    if (list.length === 0) {
      if (this.timer !== null) clearInterval(this.timer);
      this.timer = null;
    } else {
      this.timer ??= setInterval(() => (this.now = Date.now()), TICK);
    }
  }
}
