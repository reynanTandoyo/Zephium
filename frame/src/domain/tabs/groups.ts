/**
 * Tab groups (fork, T-949). A group is a named folder of open tabs in the
 * Today section; Rust owns which tabs are in it and its name. Its colour and
 * whether it is folded are presentation, remembered across restarts in the
 * bounded `ui.remembered` setting (T-936) under one key, so no schema changes.
 *
 * The value is a JSON object `{ "<group id>": "<colour>[f]" }`: one digit for
 * the colour and an `f` when the group is folded. A group whose look is the
 * default (its id's own colour, unfolded) has no entry, and the oldest entries
 * go first beyond the bound, so the key stays small however many groups come
 * and go.
 */
import { commands } from "$shared/ipc/bindings";
import { settle } from "$domain/operations";
import { remembered } from "$domain/remembered";

/** Colours a group can take; index 0 is graphite, the rest are hues. */
export const GROUP_COLOURS = 10;
export const GROUP_LOOK_KEY = "zephium.tabgroups.v1";
/** Most remembered looks; 100 entries of 36 characters fit the 4096 of a value. */
export const GROUP_LOOK_MAX = 100;

type Look = { colour: number; folded: boolean };

/** The colour a group has until the person picks one: a hue, never graphite. */
export function defaultColour(id: string): number {
  let hash = 0;
  for (let index = 0; index < id.length; index++) {
    hash = (hash * 31 + id.charCodeAt(index)) >>> 0;
  }
  return (hash % (GROUP_COLOURS - 1)) + 1;
}

function parseLooks(raw: string | null): Map<string, Look> {
  const looks = new Map<string, Look>();
  if (!raw) return looks;
  try {
    const value: unknown = JSON.parse(raw);
    if (!value || typeof value !== "object" || Array.isArray(value)) return looks;
    for (const [id, text] of Object.entries(value)) {
      if (typeof text !== "string" || !/^[0-9]f?$/.test(text)) continue;
      const colour = Number(text[0]);
      if (colour >= GROUP_COLOURS) continue;
      looks.set(id, { colour, folded: text.endsWith("f") });
    }
  } catch {
    /* A broken value means every group has its default look. */
  }
  return new Map([...looks].slice(-GROUP_LOOK_MAX));
}

let memo: { raw: string | null; looks: Map<string, Look> } | null = null;

function looks(): Map<string, Look> {
  const raw = remembered.get(GROUP_LOOK_KEY);
  if (memo?.raw !== raw) memo = { raw, looks: parseLooks(raw) };
  return memo.looks;
}

function store(next: Map<string, Look>) {
  const kept = [...next].filter(([id, look]) => look.folded || look.colour !== defaultColour(id));
  const text = JSON.stringify(
    Object.fromEntries(
      kept
        .slice(-GROUP_LOOK_MAX)
        .map(([id, look]) => [id, `${look.colour}${look.folded ? "f" : ""}`]),
    ),
  );
  if (kept.length === 0) remembered.remove(GROUP_LOOK_KEY);
  else remembered.set(GROUP_LOOK_KEY, text);
}

/** Reactive: the colour index (0..GROUP_COLOURS-1) the group shows. */
export const groupColour = (id: string): number => looks().get(id)?.colour ?? defaultColour(id);

/** Reactive: whether the person folded the group. */
export const groupFolded = (id: string): boolean => looks().get(id)?.folded ?? false;

function change(id: string, update: (look: Look) => Look) {
  const next = new Map(looks());
  const current = next.get(id) ?? { colour: defaultColour(id), folded: false };
  // Re-inserted last, so the oldest looks are the ones the bound drops.
  next.delete(id);
  next.set(id, update(current));
  store(next);
}

export function setGroupColour(id: string, colour: number) {
  if (!Number.isInteger(colour) || colour < 0 || colour >= GROUP_COLOURS) return;
  change(id, (look) => ({ ...look, colour }));
}

export function toggleGroupFolded(id: string) {
  change(id, (look) => ({ ...look, folded: !look.folded }));
}

/** Drops a group's remembered look once the group is gone. */
export function forgetGroup(id: string) {
  const current = looks();
  if (!current.has(id)) return;
  const next = new Map(current);
  next.delete(id);
  store(next);
}

/** A group is a folder at the top of the Today section. */
export function isGroupNode(node: {
  parent_id: string | null;
  section: string;
  kind: { type: string };
}): boolean {
  return node.kind.type === "folder" && node.parent_id === null && node.section === "today";
}

// A group made from the menu or the selection starts out named; the list
// opens its name for editing once the projection brings it in.
let expecting = false;

/** True once after a group was asked for, so the list can open its rename. */
export function takeExpectedGroup(): boolean {
  const was = expecting;
  expecting = false;
  return was;
}

export const expectingGroup = () => expecting;

export async function createGroup(tabIds: readonly string[], name: string) {
  expecting = true;
  const result = await settle(commands.tabGroupsRun({ type: "create", tabs: [...tabIds], name }));
  if (result.outcome !== "applied" && result.outcome !== "deferred") expecting = false;
  return result;
}

export const renameGroup = (group: string, name: string) =>
  settle(commands.tabGroupsRun({ type: "rename", group, name }));

export async function ungroup(group: string) {
  const result = await settle(commands.tabGroupsRun({ type: "ungroup", group }));
  if (result.outcome === "applied") forgetGroup(group);
  return result;
}

export async function closeGroup(group: string) {
  const result = await settle(commands.tabGroupsRun({ type: "close", group }));
  if (result.outcome === "applied" || result.outcome === "deferred") forgetGroup(group);
  return result;
}

/** Into `group`, or out of its group when `group` is null. */
export const moveTabToGroup = (tab: string, group: string | null, before: string | null = null) =>
  settle(commands.tabGroupsRun({ type: "move", tab, group, before }));
