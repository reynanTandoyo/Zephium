/**
 * The colour a person chose for a note, kept in the native `work.note_hues`
 * setting (a JSON object of note id to colour name) and read once, when the
 * first note is shown. Choices from the interface storage of an earlier
 * release are taken over once.
 */
import { SvelteMap } from "svelte/reactivity";
import { commands } from "$shared/ipc/bindings";

export const NOTE_HUES = ["lemon", "sky", "mint", "peach", "lilac", "rose"] as const;
export type NoteHue = (typeof NOTE_HUES)[number];

const SETTING = "work.note_hues";
const OLD_KEY = "zephium.work.note-hues";
/** Mirrors `zephium_core::preferences`; Rust refuses anything beyond these. */
const MAX_ENTRIES = 500;
const MAX_ID_LENGTH = 64;
const ID_SHAPE = /^[!-~]+$/;

/** Oldest choice first. */
const chosen = new SvelteMap<string, NoteHue>();
let loading: Promise<boolean> | null = null;
let writing: Promise<void> = Promise.resolve();

function usable(id: string, hue: unknown): hue is NoteHue {
  return (
    id.length <= MAX_ID_LENGTH &&
    ID_SHAPE.test(id) &&
    (NOTE_HUES as readonly unknown[]).includes(hue)
  );
}

function parse(raw: string | null | undefined): [string, NoteHue][] {
  try {
    const parsed: unknown = JSON.parse(raw || "{}");
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return [];
    return Object.entries(parsed).filter((entry): entry is [string, NoteHue] =>
      usable(entry[0], entry[1]),
    );
  } catch {
    return [];
  }
}

function oldChoices(): string | null {
  try {
    return globalThis.localStorage?.getItem(OLD_KEY) ?? null;
  } catch {
    return null;
  }
}

/** Stores what is held now; false when it was not admitted. */
async function save(): Promise<boolean> {
  while (chosen.size > MAX_ENTRIES) chosen.delete(chosen.keys().next().value!);
  try {
    const admission = await commands.settingSet(
      SETTING,
      JSON.stringify(Object.fromEntries(chosen)),
    );
    return admission.accepted;
  } catch {
    return false;
  }
}

/** False when the setting could not be read: nothing may be written over it. */
async function load(): Promise<boolean> {
  let stored: [string, NoteHue][];
  try {
    stored = parse(await commands.settingGet(SETTING));
  } catch {
    return false;
  }
  const old = oldChoices();
  // Old choices, then stored ones, then those made while the read was out.
  const merged = new Map([...parse(old), ...stored, ...chosen]);
  chosen.clear();
  for (const [id, hue] of merged) chosen.set(id, hue);
  if (old !== null && (await save())) {
    try {
      globalThis.localStorage?.removeItem(OLD_KEY);
    } catch {
      // Taken over again next time; the stored choices win.
    }
  }
  return true;
}

function start(): Promise<boolean> {
  loading ??= load().then((read) => {
    if (!read) loading = null;
    return read;
  });
  return loading;
}

/** A note's soft hue: the one the person chose, else one of six by its id, the same every time. */
export function noteHue(id: string): NoteHue {
  void start();
  const own = chosen.get(id);
  if (own) return own;
  let hash = 0;
  for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return NOTE_HUES[hash % NOTE_HUES.length]!;
}

/** Keeps the choice at once; while a save fails it stays for this session. */
export function chooseNoteHue(id: string, hue: NoteHue) {
  if (!usable(id, hue)) return;
  chosen.delete(id);
  chosen.set(id, hue);
  const read = start();
  writing = writing.then(async () => {
    if (await read) await save();
  });
}

/** Resolves when the read and every write asked for so far have settled. */
export async function noteHuesSettled(): Promise<void> {
  await start();
  await writing;
}
