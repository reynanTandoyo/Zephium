import * as tools from "./tools.svelte";
import * as notices from "./notice.svelte";
import { tabs } from "$domain/tabs";
import { panelUrl, webPanels, type PinResult } from "$domain/web-panels";
import * as m from "$shared/i18n/messages";
import { IS_WINDOWS } from "$shared/platform";

/**
 * Fork (T-957): which pinned site the tool column shows, if any. The column
 * itself belongs to the tool host (`activeTool() === "web"`); this is only
 * the address it shows, so the dock can light the row that is open.
 */
let url = $state<string | null>(null);

export const activeUrl = () => (tools.activeTool() === "web" ? url : null);

/** Opens `panel` in the column, or closes it if it is the one showing. */
export function toggle(panel: string): boolean {
  if (tools.activeTool() === "web" && url === panel) {
    close();
    return true;
  }
  const previous = url;
  url = panel;
  if (!tools.openWeb()) {
    url = previous;
    return false;
  }
  return true;
}

export function close() {
  url = null;
  if (tools.activeTool() === "web") tools.close();
}

/** Opens `panel` in the column if it is not the one showing. */
export function open(panel: string): boolean {
  if (tools.activeTool() === "web" && url === panel) return true;
  return toggle(panel);
}

/**
 * Turns a tab into a side panel: its site is pinned for the profile, shown in
 * the column, and the tab ends. A full list, a page that is not a web address
 * or a private window pins nothing and leaves the tab where it is.
 */
export function pinTab(id: string): PinResult | "unavailable" {
  const profile = tabs.profile();
  const tab = tabs.tabs().find((candidate) => candidate.id === id);
  if (!profile || profile.kind === "incognito" || !tab?.url) return "unavailable";
  // Only Windows stands a page over the column; elsewhere nothing is pinned.
  if (!IS_WINDOWS) {
    notices.show(m.web_panel_unavailable());
    return "unavailable";
  }
  const address = panelUrl(tab.url);
  if (address === null) return "invalid";
  const result = webPanels.pin(profile.id, tab.url, tab.title);
  if (result === "full") {
    notices.show(m.web_panel_full());
    return result;
  }
  if (result === "invalid") return result;
  if (open(address)) tabs.close(id);
  else notices.show(m.web_panel_unavailable());
  return result;
}
