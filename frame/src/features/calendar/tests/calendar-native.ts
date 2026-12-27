import { vi } from "vitest";
import type {
  CalendarAccountV1,
  CalendarError,
  CalendarOccurrenceV1,
  CalendarV1,
} from "$shared/ipc/bindings";
import { mockBindings } from "$shared/testing/bindings";

// The native side of the Calendar page tests. It imports no part of the
// interface, because their `vi.mock` calls load it before the interface.

export type Server = {
  accounts: CalendarAccountV1[];
  calendars: CalendarV1[];
  events: CalendarOccurrenceV1[];
  next: number;
  fail: CalendarError | null;
  discoverFails: boolean;
};

export const native = {
  server: null as unknown as Server,
  create: vi.fn(),
  update: vi.fn(),
  updateOccurrence: vi.fn(),
  removeOccurrence: vi.fn(),
  remove: vi.fn(),
  addAccount: vi.fn(),
  open: vi.fn(),
  createTask: vi.fn(),
  findTask: vi.fn(),
  signIn: vi.fn(),
  addOauth: vi.fn(),
  discard: vi.fn(),
  cancel: vi.fn(),
  takeOpen: vi.fn(),
  search: vi.fn(),
  setDisplay: vi.fn(),
  importIcs: vi.fn(),
  exportIcs: vi.fn(),
  importDropped: vi.fn(),
};

export const ok = <T>(data: T) => ({ status: "ok" as const, data });
export const err = (error: CalendarError) => ({ status: "error" as const, error });

/** What stands in for `$shared/ipc/bindings`. */
export function nativeBindings() {
  return mockBindings({
    calendarAccounts: async () => ok(native.server.accounts),
    calendarCalendars: async () => ok(native.server.calendars),
    calendarEvents: async () => ok({ occurrences: [...native.server.events], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarDiscover: async () =>
      native.server.discoverFails
        ? err("not_found")
        : ok({ server_url: "https://cal.example.com/dav", username: "me@example.com" }),
    calendarAddAccount: native.addAccount,
    calendarCreateEvent: native.create,
    calendarUpdateEvent: native.update,
    calendarUpdateOccurrence: native.updateOccurrence,
    calendarDeleteOccurrence: native.removeOccurrence,
    calendarDeleteEvent: native.remove,
    browserOpenMeetingUrl: native.open,
    oauthSignIn: native.signIn,
    calendarAddOauthAccount: native.addOauth,
    oauthDiscardGrant: native.discard,
    oauthCancelSignIn: native.cancel,
    calendarTakeOpenRequest: native.takeOpen,
    calendarSearch: native.search,
    calendarSetDisplay: native.setDisplay,
    calendarImportIcs: native.importIcs,
    calendarExportIcs: native.exportIcs,
    calendarImportDropped: native.importDropped,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
}

/** What stands in for `$domain/resources`. */
export const resources = {
  taskSession: () => ({ create: native.createTask }),
  findLinkedTask: native.findTask,
};

/** What stands in for `$domain/tabs`. */
export const profileTabs = {
  tabs: { profile: () => ({ id: "00000000000000000000000701", name: "Alex", kind: "default" }) },
};
