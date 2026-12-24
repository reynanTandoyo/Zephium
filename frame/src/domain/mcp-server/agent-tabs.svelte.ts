import { commands } from "$shared/ipc/bindings";
import type { McpServerAgentTabs } from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";
import { observe } from "$shared/lib/observe";

const TIMEOUT = 9000;

/**
 * The tabs an outside AI app is reading or working in. Rust owns the list; this
 * mirrors it and posts the person's Stop.
 */
class McpAgentTabs {
  private list = $state.raw<McpServerAgentTabs>([]);
  private revision = 0;
  private started = false;

  /** Subscribe before the first read: a change in between is never lost. Safe to repeat. */
  async start() {
    if (this.started) return;
    this.started = true;
    await events.mcpServerAgentTabs.listen((event) => this.adopt(event.payload));
    const revision = this.revision;
    const response = await observe(
      Promise.resolve().then(() => commands.mcpServerAgentTabs()),
      TIMEOUT,
    );
    // A list announced meanwhile is newer than this answer.
    if (revision === this.revision && response.state === "received") this.adopt(response.value);
  }

  appFor(tabId: string): string | null {
    return this.list.find((entry) => entry.tab === tabId)?.app_label ?? null;
  }

  /** The badge leaves only when Rust sends the new list. */
  async stop(tabId: string) {
    await observe(
      Promise.resolve().then(() => commands.mcpServerStopAgentTab(tabId)),
      TIMEOUT,
    );
  }

  private adopt(list: McpServerAgentTabs) {
    this.revision++;
    this.list = list;
  }
}

export const mcpAgentTabs = new McpAgentTabs();
