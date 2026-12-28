import { afterEach, expect, test, vi } from "vitest";

const host = vi.hoisted(() => ({
  changed: [] as ((event: { payload: { list: string } }) => void)[],
  rules: vi.fn(),
  setRules: vi.fn(),
  contacts: vi.fn(),
  setContacts: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailRules: host.rules,
    mailSetRules: host.setRules,
    mailSavedContacts: host.contacts,
    mailSetSavedContacts: host.setContacts,
  });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    mailListsChanged: {
      listen: (listener: (event: { payload: { list: string } }) => void) => {
        host.changed.push(listener);
        return Promise.resolve(() => {
          host.changed.splice(host.changed.indexOf(listener), 1);
        });
      },
    },
  },
}));

const { MailRules } = await import("../rules.svelte");
const { MailAddressBook } = await import("../address-book.svelte");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const announce = (list: string) => host.changed.forEach((run) => run({ payload: { list } }));
const rule = (contains: string) => ({
  field: "from",
  contains,
  action: "flag",
  folder: null,
  enabled: true,
});

afterEach(() => {
  host.changed.length = 0;
  vi.resetAllMocks();
});

test("a rule the AI added shows, and the person's typing and next save keep it", async () => {
  host.rules.mockReturnValue(ok([rule("boss")]));
  host.setRules.mockReturnValue(ok(null));
  const rules = new MailRules();
  await rules.load("acc-1");
  rules.update(rules.rules[0]!.key, { contains: "chief " });
  host.rules.mockReturnValue(ok([rule("boss"), rule("bill")]));
  announce("rules");
  await vi.waitFor(() => expect(rules.rules).toHaveLength(2));
  expect(rules.rules.map((r) => r.contains)).toEqual(["chief ", "bill"]);
  await rules.save();
  expect(host.setRules).toHaveBeenCalledExactlyOnceWith("acc-1", [rule("chief"), rule("bill")]);
  rules.dispose();
  expect(host.changed).toHaveLength(0);
});

test("a contact the AI added or removed shows, and the next save keeps that", async () => {
  const ann = { name: "Ann", email: "ann@example.org" };
  const bob = { name: "Bob", email: "bob@example.org" };
  const cy = { name: "Cy", email: "cy@example.org" };
  host.contacts.mockReturnValue(ok([ann, bob]));
  host.setContacts.mockReturnValue(ok(null));
  const book = new MailAddressBook();
  await book.load();
  book.add("dee@example.org", "Dee");
  host.contacts.mockReturnValue(ok([ann, cy]));
  announce("contacts");
  await vi.waitFor(() => expect(book.contacts.map((c) => c.name)).toContain("Cy"));
  expect(book.contacts.map((c) => c.name)).toEqual(["Dee", "Cy", "Ann"]);
  await book.save();
  expect(host.setContacts.mock.calls[0]![0]).toHaveLength(3);
  book.dispose();
});

test("a contact the person removed stays removed", async () => {
  const ann = { name: "Ann", email: "ann@example.org" };
  host.contacts.mockReturnValue(ok([ann]));
  const book = new MailAddressBook();
  await book.load();
  book.remove(book.contacts[0]!.key);
  host.contacts.mockReturnValue(ok([ann, { name: "Cy", email: "cy@example.org" }]));
  announce("contacts");
  await vi.waitFor(() => expect(book.contacts).toHaveLength(1));
  expect(book.contacts[0]!.name).toBe("Cy");
  book.dispose();
});
