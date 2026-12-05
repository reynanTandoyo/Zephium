import type { MailFolderV1 } from "$shared/ipc/bindings";

type FolderGroups = { system: MailFolderV1[]; labels: MailFolderV1[] };

/**
 * Splits an account's folders, as `MailStore.foldersOf` orders them, into the
 * special-use folders (inbox, drafts, sent, archive, junk, trash) and the
 * rest: Gmail labels or a server's own folders. Both keep the given order.
 *
 * Only the folder list uses it, so it stays here rather than in `$domain/mail`:
 * the sidebar loads that barrel lazily at startup, and exporting this helper
 * from it changed how the bundler splits the browser's startup graph (99
 * requests instead of 23, over the native budget of 24; T-538).
 */
export function splitFolders(folders: readonly MailFolderV1[]): FolderGroups {
  const system: MailFolderV1[] = [];
  const labels: MailFolderV1[] = [];
  for (const folder of folders) (folder.role === "other" ? labels : system).push(folder);
  return { system, labels };
}
