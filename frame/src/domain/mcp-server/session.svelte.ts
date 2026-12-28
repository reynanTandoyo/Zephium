import { commands } from "$shared/ipc/bindings";
import type {
  McpServerActivityV1,
  McpServerAppKindV1,
  McpServerAreaV1,
  McpServerErrorV1,
  McpServerRightsV1,
  McpServerSnippetV1,
  McpServerStateV1,
} from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";
import { observe } from "$shared/lib/observe";

const TIMEOUT = 9000;

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: McpServerErrorV1 };

/**
 * AI access for outside apps, as Rust keeps it. A change shows only once Rust
 * answers or announces it.
 */
export class McpServerSession {
  /** Null until the first answer. */
  state = $state.raw<McpServerStateV1 | null>(null);
  activity = $state.raw<McpServerActivityV1[]>([]);
  /** A change is in flight. */
  busy = $state(false);
  /** Why the last request did not succeed. */
  error = $state<McpServerErrorV1 | null>(null);
  lastSnippet = $state.raw<McpServerSnippetV1 | null>(null);
  private active = false;
  private activityLimit = 50;
  private generation = 0;
  private unsubscribe: (() => void) | null = null;
  private lifetime = new AbortController();

  /** Subscribe before the first read: a change in between is never lost. */
  async start() {
    if (this.active) return;
    this.active = true;
    const generation = ++this.generation;
    this.lifetime = new AbortController();
    const unsubscribe = await events.mcpServerChanged.listen((event) => {
      this.state = event.payload;
    });
    if (generation !== this.generation) {
      unsubscribe();
      return;
    }
    this.unsubscribe = unsubscribe;
    await this.load();
  }

  stop() {
    this.active = false;
    this.generation++;
    this.lifetime.abort();
    this.lifetime = new AbortController();
    this.unsubscribe?.();
    this.unsubscribe = null;
    this.busy = false;
    // The setup holds the app's key; do not keep it past the page.
    this.lastSnippet = null;
  }

  load() {
    return this.settle(
      () => commands.mcpServerState(),
      (state) => (this.state = state),
    );
  }

  setEnabled(on: boolean) {
    return this.change(
      () => commands.mcpServerSetEnabled(on),
      (state) => (this.state = state),
    );
  }

  connect(kind: McpServerAppKindV1, label: string) {
    return this.change(
      () => commands.mcpServerConnect({ kind, label }),
      (result) => this.unwrap(result, (snippet) => (this.lastSnippet = snippet)),
    );
  }

  snippet(appId: string, areas: McpServerAreaV1[]) {
    return this.change(
      () => commands.mcpServerSnippet(appId, areas),
      (result) => this.unwrap(result, (snippet) => (this.lastSnippet = snippet)),
    );
  }

  setRights(rights: McpServerRightsV1) {
    return this.change(
      () => commands.mcpServerSetRights(rights),
      (result) => this.unwrap(result, (state) => (this.state = state)),
    );
  }

  disconnect(appId: string) {
    return this.change(
      () => commands.mcpServerDisconnect(appId),
      (result) =>
        this.unwrap(result, (state) => {
          this.state = state;
          if (this.lastSnippet?.app_id === appId) this.lastSnippet = null;
        }),
    );
  }

  setUp(appId: string, areas: McpServerAreaV1[]) {
    return this.change(
      () => commands.mcpServerSetUp(appId, areas),
      (result) => this.unwrap(result, () => {}),
    );
  }

  loadActivity(limit: number) {
    this.activityLimit = limit;
    return this.settle(
      () => commands.mcpServerActivity(limit),
      (activity) => (this.activity = activity),
    );
  }

  /** Puts back what one activity row changed; the list is read again either way. */
  async undo(id: string) {
    if (this.busy) return false;
    const generation = this.generation;
    const ok = await this.change(
      () => commands.mcpServerUndo(id),
      (done) => done,
    );
    if (generation !== this.generation) return false;
    const failed = ok ? null : (this.error ?? "unavailable");
    await this.loadActivity(this.activityLimit);
    // The reload clears the error; a failed Undo must stay visible.
    if (failed && generation === this.generation) this.error = failed;
    return ok;
  }

  clearActivity() {
    return this.change(
      () => commands.mcpServerClearActivity(),
      (cleared) => {
        if (!cleared) {
          this.error = "unavailable";
          return false;
        }
        this.activity = [];
      },
    );
  }

  /** Never held back by another change in flight. */
  stopAll() {
    return this.settle(
      () => commands.mcpServerStopAll(),
      (state) => (this.state = state),
    );
  }

  private async change<T>(request: () => Promise<T>, adopt: (value: T) => unknown) {
    if (this.busy) return false;
    this.busy = true;
    const generation = this.generation;
    const ok = await this.settle(request, adopt);
    if (generation === this.generation) this.busy = false;
    return ok;
  }

  /** `adopt` returns false when the answer is a refusal. */
  private async settle<T>(request: () => Promise<T>, adopt: (value: T) => unknown) {
    const generation = this.generation;
    this.error = null;
    const response = await observe(Promise.resolve().then(request), TIMEOUT, this.lifetime.signal);
    if (generation !== this.generation) return false;
    if (response.state !== "received") {
      this.error = "unavailable";
      return false;
    }
    return adopt(response.value) !== false;
  }

  private unwrap<T>(result: Result<T>, adopt: (data: T) => void) {
    if (result.status === "error") {
      this.error = result.error;
      return false;
    }
    adopt(result.data);
    return true;
  }
}
