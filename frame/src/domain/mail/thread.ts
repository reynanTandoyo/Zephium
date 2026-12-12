import type { MailMessageV1 } from "$shared/ipc/bindings";

/** One message of the list with where it lives. */
export type MailRow = {
  /** Unique across accounts and folders: `account/folder/uid`. */
  key: string;
  account: string;
  folder: string;
  message: MailMessageV1;
};

export type MailThread = {
  /** The key of the newest row; stable while the thread keeps its newest message. */
  key: string;
  /** Oldest first. */
  rows: MailRow[];
  /** The newest row, which stands for the thread in the list. */
  latest: MailRow;
  subject: string;
  unread: number;
  flagged: boolean;
  attachments: boolean;
};

export const rowKey = (account: string, folder: string, uid: number) =>
  `${account}/${folder}/${uid}`;

/** Strips reply and forward prefixes, in the common languages, for display. */
export function baseSubject(subject: string): string {
  let value = subject.trim();
  const prefix = /^(?:re|fw|fwd|aw|wg|sv|vs|r|tr|rv|enc|res)\s*(?:\[\d+\])?\s*:\s*/iu;
  while (prefix.test(value)) value = value.replace(prefix, "");
  return value.trim();
}

const idOf = (value: string | null | undefined) => {
  const trimmed = value?.trim().replace(/^<|>$/gu, "");
  return trimmed ? trimmed.toLowerCase() : null;
};

const dateOf = (row: MailRow) => row.message.date ?? 0;

const pushTo = (map: Map<string, number[]>, key: string, value: number) => {
  const list = map.get(key);
  if (list) list.push(value);
  else map.set(key, [value]);
};

/** A thread and the lowest row index in it, which keeps equal threads in the order they arrived. */
type Entry = { thread: MailThread; first: number };

/**
 * How threads are ordered: newest first, or by their first row as the rows
 * arrived. A search shown folder by folder (T-777) uses arrival, so hits that
 * come later go below the ones already shown and nothing moves (DEC-022).
 */
export type ThreadOrder = "newest" | "arrival";

/**
 * Threads built a page at a time (T-411). Rows are joined by `References`,
 * `In-Reply-To` and a shared Message-ID inside one account, the same rules as
 * a full build. Adding rows unions them with the groups they touch, so only
 * those groups are rebuilt; the rest keep their threads.
 */
export class ThreadIndex {
  private rows: MailRow[] = [];
  /** The row objects held, so a store can tell which rows are new. */
  private known = new Set<MailRow>();
  private parent: number[] = [];
  /** The row indices of each group, by its root. */
  private members = new Map<number, number[]>();
  /** Row indices by account and own Message-ID. */
  private byId = new Map<string, number[]>();
  /** Row indices that name a Message-ID in References or In-Reply-To. */
  private namedBy = new Map<string, number[]>();
  private entries = new Map<number, Entry>();
  /** Roots whose thread must be rebuilt before the next read. */
  private dirty = new Set<number>();
  private sorted: MailThread[] | null = null;
  private order: ThreadOrder = "newest";

  /** Forgets every row. */
  reset() {
    this.rows = [];
    this.known = new Set();
    this.parent = [];
    this.members = new Map();
    this.byId = new Map();
    this.namedBy = new Map();
    this.entries = new Map();
    this.dirty = new Set();
    this.sorted = null;
  }

  /** Adds rows in order; the rows of earlier pages stay as they are. */
  add(rows: readonly MailRow[]) {
    for (const row of rows) {
      const index = this.rows.length;
      const own = idOf(row.message.message_id);
      this.rows.push(row);
      this.known.add(row);
      this.parent.push(index);
      this.members.set(index, [index]);
      this.dirty.add(index);
      // A pair is joined once, when its later row arrives: this row names
      // earlier rows, and later rows that name this one find it below.
      for (const raw of [...row.message.references, row.message.in_reply_to ?? ""]) {
        const id = idOf(raw);
        if (!id || id === own) continue;
        const key = `${row.account}\n${id}`;
        for (const other of this.byId.get(key) ?? []) this.join(index, other);
        pushTo(this.namedBy, key, index);
      }
      if (own) {
        const key = `${row.account}\n${own}`;
        // The same message in two folders (a copy in Sent and Inbox) is one entry.
        for (const other of this.byId.get(key) ?? []) this.join(index, other);
        for (const other of this.namedBy.get(key) ?? []) this.join(index, other);
        pushTo(this.byId, key, index);
      }
    }
    this.sorted = null;
  }

  /** Threads of every row added, newest first or as they arrived (see {@link ThreadOrder}). */
  threads(): MailThread[] {
    if (this.dirty.size) {
      for (const root of this.dirty) {
        const list = this.members.get(root);
        if (list) this.entries.set(root, this.entryOf(list));
      }
      this.dirty.clear();
      this.sorted = null;
    }
    if (!this.sorted) {
      const entries = [...this.entries.values()];
      if (this.order === "arrival") {
        entries.sort((a, b) => a.first - b.first);
      } else {
        entries.sort(
          (a, b) =>
            dateOf(b.thread.latest) - dateOf(a.thread.latest) ||
            b.thread.latest.message.uid - a.thread.latest.message.uid ||
            a.first - b.first,
        );
      }
      this.sorted = entries.map((entry) => entry.thread);
    }
    return [...this.sorted];
  }

  /**
   * Brings the index to exactly `rows`: rows it has not seen are added, and
   * when a row it holds is gone it starts again from `rows`.
   */
  sync(rows: readonly MailRow[], order: ThreadOrder = "newest"): MailThread[] {
    if (order !== this.order) {
      this.order = order;
      this.sorted = null;
    }
    const present = new Set(rows);
    for (const row of this.known) {
      if (!present.has(row)) {
        this.reset();
        break;
      }
    }
    this.add(rows.filter((row) => !this.known.has(row)));
    return this.threads();
  }

  private find(index: number): number {
    let root = index;
    while (this.parent[root] !== root) root = this.parent[root]!;
    let walk = index;
    while (this.parent[walk] !== root) {
      const next = this.parent[walk]!;
      this.parent[walk] = root;
      walk = next;
    }
    return root;
  }

  private join(a: number, b: number) {
    let big = this.find(a);
    let small = this.find(b);
    if (big === small) return;
    if ((this.members.get(big)?.length ?? 0) < (this.members.get(small)?.length ?? 0)) {
      [big, small] = [small, big];
    }
    this.parent[small] = big;
    const merged = this.members.get(big)!;
    for (const index of this.members.get(small)!) merged.push(index);
    this.members.delete(small);
    this.entries.delete(small);
    this.dirty.delete(small);
    this.dirty.add(big);
  }

  private entryOf(list: readonly number[]): Entry {
    // Rows in index order first, so equal dates keep their arrival order as a full build does.
    const indices = [...list].sort((a, b) => a - b);
    const group = indices.map((index) => this.rows[index]!);
    group.sort((a, b) => dateOf(a) - dateOf(b) || a.message.uid - b.message.uid);
    const latest = group[group.length - 1]!;
    return {
      first: indices[0]!,
      thread: {
        key: latest.key,
        rows: group,
        latest,
        subject: baseSubject(group[0]!.message.subject) || group[0]!.message.subject,
        unread: group.filter((row) => !row.message.flags.seen).length,
        flagged: group.some((row) => row.message.flags.flagged),
        attachments: group.some((row) => row.message.has_attachments),
      },
    };
  }
}

/**
 * Groups messages into threads by `References` and `In-Reply-To`. Messages
 * are joined when one names the other's Message-ID; threads never cross
 * accounts. Subjects are not used to join, so two unrelated "Hello" mails
 * stay apart. Newest thread first.
 */
export function buildThreads(rows: readonly MailRow[]): MailThread[] {
  const index = new ThreadIndex();
  index.add(rows);
  return index.threads();
}
