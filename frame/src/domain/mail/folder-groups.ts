import type { MailFolderV1 } from "$shared/ipc/bindings";

type FolderGroups = { system: MailFolderV1[]; labels: MailFolderV1[] };

/**
 * Splits an account's folders, as `MailStore.foldersOf` orders them, into the
 * special-use folders (inbox, drafts, sent, archive, junk, trash) and the
 * rest: Gmail labels or a server's own folders. Both keep the given order.
 */
export function splitFolders(folders: readonly MailFolderV1[]): FolderGroups {
  const system: MailFolderV1[] = [];
  const labels: MailFolderV1[] = [];
  for (const folder of folders) (folder.role === "other" ? labels : system).push(folder);
  return { system, labels };
}
