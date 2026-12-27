/** What stands in for `$shared/ipc/bindings` in the Settings size tests. It imports nothing of the interface. */
export function nativeBindings() {
  const known: Record<string, (...args: never[]) => Promise<unknown>> = {
    loginItemStatus: async () => ({ supported: true, enabled: false, needs_approval: false }),
    defaultBrowserStatus: async () => ({ is_default: false, can_request: true }),
    aboutInfo: async () => ({ version: "1.0.0-beta.2", os: "Windows 11", arch: "x64" }),
    updateStatus: async () => ({ state: "upToDate" }),
    settingGet: async () => null,
    keymapEntries: async () => [],
    mailAccounts: async () => ({ status: "ok", data: [] }),
    mailSavedSearches: async () => ({ status: "ok", data: [] }),
    mailScheduled: async () => ({ status: "ok", data: [] }),
    mailSnoozed: async () => ({ status: "ok", data: [] }),
    mailSavedContacts: async () => ({ status: "ok", data: [] }),
    mailCryptoTools: async () => ({
      status: "ok",
      data: { openpgp: false, smime: false, search: false },
    }),
    workAiApps: async () => ({ apps: [] }),
    webExtensionList: async () => ({ status: "ok", data: [] }),
  };
  return {
    commands: new Proxy(known, {
      get: (target, key) =>
        typeof key === "string" ? (target[key] ?? (async () => null)) : undefined,
    }),
  };
}
