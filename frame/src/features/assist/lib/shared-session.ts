import { AssistSession } from "./assist-session.svelte";

/**
 * One Ask Zephium session per profile, shared by the side panel and the full
 * page (T-793). Switching between them hands the session over instead of
 * closing it, so the chat, its scroll place and a running answer carry on:
 * closing a session tells Rust to close the Space, and a running answer goes
 * on in Rust (T-1440).
 *
 * A host takes the session with `acquire` and gives it back with `release`.
 * The last release closes it at once, unless a host said with `handOff` that
 * another is about to take it, or left with `releaseMoving`; then it waits a
 * short while for that host.
 */
type Entry = {
  session: AssistSession;
  holders: number;
  /** Set while a hand-off waits for the next host. */
  waiting: ReturnType<typeof setTimeout> | null;
};

/** Long enough for a page to open and its chunk to load; short enough that a failed switch lets go. */
const HAND_OFF_MS = 10_000;

const shared = new Map<string, Entry>();

function close(entry: Entry) {
  if (entry.waiting !== null) clearTimeout(entry.waiting);
  entry.waiting = null;
  if (shared.get(entry.session.profile) === entry) shared.delete(entry.session.profile);
  entry.session.dispose();
}

/** The profile's session, started on first use. */
export function acquire(profile: string): AssistSession {
  let entry = shared.get(profile);
  if (!entry) {
    entry = { session: new AssistSession(profile), holders: 0, waiting: null };
    shared.set(profile, entry);
    void entry.session.start();
  }
  if (entry.waiting !== null) clearTimeout(entry.waiting);
  entry.waiting = null;
  entry.holders++;
  return entry.session;
}

/** A host lets go; the session closes once no host holds it and none is expected. */
export function release(session: AssistSession) {
  const entry = shared.get(session.profile);
  if (!entry || entry.session !== session || entry.holders === 0) return;
  entry.holders--;
  if (entry.holders === 0 && entry.waiting === null) close(entry);
}

/**
 * The session is about to move to another host (the panel opening in full,
 * or the page docking back): it outlives its last release until that host
 * takes it, or until `HAND_OFF_MS` passes without one.
 */
export function handOff(session: AssistSession) {
  const entry = shared.get(session.profile);
  if (!entry || entry.session !== session) return;
  if (entry.waiting !== null) clearTimeout(entry.waiting);
  entry.waiting = setTimeout(() => {
    entry.waiting = null;
    if (entry.holders === 0) close(entry);
  }, HAND_OFF_MS);
}

/**
 * A panel left the screen. While its tool stays open it only moves, from the tool
 * column to the sheet over Mail, Calendar or Work or back, and the new place takes
 * the session a moment later: closing it in between does not stop a running
 * answer, which Rust lets go on (T-1440; T-1435). A tool that is closed closes the
 * session at once. `stays` is asked again
 * after the teardown, because inside it a signal may still answer its old value.
 */
export function releaseMoving(session: AssistSession, stays: () => boolean) {
  const entry = shared.get(session.profile);
  if (!entry || entry.session !== session || entry.waiting !== null || !stays()) {
    release(session);
    return;
  }
  handOff(session);
  release(session);
  queueMicrotask(() => {
    if (entry.waiting !== null && entry.holders === 0 && !stays()) close(entry);
  });
}
