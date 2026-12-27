/**
 * Essentials (fork, T-1313). Native owns which tabs are Essentials, their
 * order, each one's own name and its start page. This module joins the
 * projected Essentials with their tabs for the frame, asks native for an edit
 * or an addition, and holds the one Edit request the right-click menu, the
 * Edit window and Settings share. Nothing here claims a change succeeded:
 * `edit` and `add` settle on native's answer.
 */
import { commands } from "$shared/ipc/bindings";
import { settle } from "$domain/operations";
import { sidebarNodes, tabs } from "./tabs.svelte";

/** The Essential whose Edit is asked for, or null when none is. */
let request = $state<string | null>(null);

/** Reactive: the id of the Essential being edited, or null. */
export const editing = () => request;

export function openEdit(id: string) {
  request = id;
}

export function closeEdit() {
  request = null;
}

/** Changes an Essential's own name and start page; native checks the address. */
export const edit = (id: string, name: string, url: string) =>
  settle(commands.essentialEdit(id, name, url));

/** Adds an Essential for an address; native checks the address. */
export const add = (url: string) => settle(commands.essentialAdd(url));

/** The Essentials in the order native keeps them, each joined with its tab.
 *  `name` is the person's own name, or the tab's title when it has none;
 *  `startUrl` is where a closed Essential opens. */
export function list() {
  const byId = new Map(tabs().map((tab) => [tab.id, tab] as const));
  return sidebarNodes().flatMap((node) => {
    const kind = node.kind;
    if (kind.type !== "tab" || node.section !== "favorites") return [];
    // Every tab a node names is projected with the nodes; a miss is skipped.
    const tab = byId.get(kind.tab_id);
    if (tab === undefined) return [];
    return [
      {
        id: tab.id,
        icon: tab.icon,
        name: tab.essential?.name || tab.title,
        startUrl: tab.essential?.start_url ?? tab.url ?? "",
        url: tab.url,
      },
    ];
  });
}
