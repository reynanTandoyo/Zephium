import { vi } from "vitest";
import type { WorkAiAppV1 } from "$shared/ipc/bindings";
import { mockBindings } from "$shared/testing/bindings";

// The native side of the mail menu tests. It imports no part of the interface,
// because their `vi.mock` calls load it before the interface.

// The Ask AI rows follow the installed AI apps; the tab's profile is a regular one.
export const aiState = {
  apps: [] as WorkAiAppV1[],
  settings: {} as Record<string, string>,
  openTool: vi.fn(),
};

export const native = {
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  move: vi.fn(),
  copy: vi.fn(),
  del: vi.fn(),
  source: vi.fn(),
  exportEml: vi.fn(),
  watch: vi.fn(),
  markRead: vi.fn(),
  sync: vi.fn(),
  removeAccount: vi.fn(),
  updateAccount: vi.fn(),
  create: vi.fn(),
  rename: vi.fn(),
  impact: vi.fn(),
  deleteFolder: vi.fn(),
  empty: vi.fn(),
  rules: vi.fn(),
  framePrint: vi.fn(),
};

/** What stands in for `$shared/ipc/bindings`. */
export function nativeBindings() {
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
    mailMove: native.move,
    mailCopy: native.copy,
    mailDelete: native.del,
    mailSource: native.source,
    mailExportEml: native.exportEml,
    mailWatch: native.watch,
    mailMarkFolderRead: native.markRead,
    mailSync: native.sync,
    mailRemoveAccount: native.removeAccount,
    mailUpdateAccount: native.updateAccount,
    mailCreateFolder: native.create,
    mailRenameFolder: native.rename,
    mailFolderDeleteImpact: native.impact,
    mailDeleteFolder: native.deleteFolder,
    mailEmptyFolder: native.empty,
    mailRules: native.rules,
    framePrint: native.framePrint,
    workAiApps: async () => ({ apps: aiState.apps }),
    settingGet: async (key: string) => aiState.settings[key] ?? null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
  } as never);
}
