// The native side of the Edit window's test: what it was asked, and whether it
// accepts. Loaded by the bindings mock, so it imports no bindings at run time.
import { vi } from "vitest";
import { mockBindings } from "$shared/testing/bindings";

export const native = {
  accept: true,
  edit: vi.fn(async (_id: string, _name: string, _url: string) => ({
    accepted: native.accept,
    operation_id: null,
  })),
};

export const bindings = () =>
  mockBindings({
    tabsBootstrap: async () => {},
    chromeModal: async () => null as never,
    essentialEdit: native.edit,
  });
