import { commands, type ReadingListItemView } from "$shared/ipc/bindings";

let items = $state.raw<ReadingListItemView[]>([]);
let loadedProfile = $state<string | null>(null);
let loading = $state(false);
let error = $state(false);

const unreadCount = $derived(items.filter((item) => item.read_at === null).length);

async function refresh(profile: string) {
  if (!profile || profile === "unbound") {
    items = [];
    loadedProfile = null;
    error = false;
    return;
  }
  loading = true;
  error = false;
  try {
    const res = await commands.readingListCall(profile, { kind: "list" });
    if (res.kind === "list") {
      items = res.items;
      loadedProfile = profile;
    } else {
      error = true;
    }
  } catch {
    error = true;
  } finally {
    loading = false;
  }
}

async function add(profile: string, url: string, title: string): Promise<boolean> {
  if (!profile || profile === "unbound" || !url) return false;
  try {
    const res = await commands.readingListCall(profile, { kind: "add", url, title });
    if (res.kind === "added") {
      items = [res.item, ...items.filter((existing) => existing.id !== res.item.id)];
      loadedProfile = profile;
      return true;
    }
  } catch {
    // Best effort
  }
  return false;
}

async function markRead(profile: string, id: string, read: boolean): Promise<boolean> {
  if (!profile || profile === "unbound") return false;
  try {
    const res = await commands.readingListCall(profile, { kind: "mark_read", id, read });
    if (res.kind === "marked") {
      const now = read ? String(Date.now()) : null;
      items = items.map((item) => (item.id === id ? { ...item, read_at: now } : item));
      return true;
    }
  } catch {
    // Best effort
  }
  return false;
}

async function remove(profile: string, id: string): Promise<boolean> {
  if (!profile || profile === "unbound") return false;
  try {
    const res = await commands.readingListCall(profile, { kind: "remove", id });
    if (res.kind === "removed") {
      items = items.filter((item) => item.id !== id);
      return true;
    }
  } catch {
    // Best effort
  }
  return false;
}

export const readingList = {
  items: () => items,
  unreadCount: () => unreadCount,
  loadedProfile: () => loadedProfile,
  loading: () => loading,
  error: () => error,
  refresh,
  add,
  markRead,
  remove,
};
