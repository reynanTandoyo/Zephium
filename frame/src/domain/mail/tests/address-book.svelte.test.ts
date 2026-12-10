import { afterEach, expect, test, vi } from "vitest";

const host = vi.hoisted(() => ({ list: vi.fn(), save: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ mailSavedContacts: host.list, mailSetSavedContacts: host.save });
});

const { MailAddressBook, MAX_CONTACT_NAME, contactProblem } =
  await import("../address-book.svelte");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (error: string) => Promise.resolve({ status: "error" as const, error });

afterEach(() => {
  host.list.mockReset();
  host.save.mockReset();
});

test("a contact needs a real address, a short one-line name and no twin above it", () => {
  expect(contactProblem({ name: "Ann", email: "ann@example.org" })).toBeNull();
  expect(contactProblem({ name: "", email: "ann" })).toBe("bad_email");
  expect(contactProblem({ name: "x".repeat(MAX_CONTACT_NAME + 1), email: "a@example.org" })).toBe(
    "name_too_long",
  );
  expect(contactProblem({ name: "a\nBcc: x", email: "a@example.org" })).toBe("name_too_long");
  expect(
    contactProblem({ name: "", email: "ANN@example.org " }, [{ email: "ann@example.org" }]),
  ).toBe("duplicate");
});

test("the saved list loads, is edited locally and is saved trimmed, newest first", async () => {
  host.list.mockReturnValue(ok([{ name: "Ann", email: "ann@example.org" }]));
  host.save.mockReturnValue(ok(null));
  const book = new MailAddressBook();
  await book.load();
  expect(book.state).toBe("ready");
  book.add();
  expect(book.valid).toBe(false);
  expect(await book.save()).toBe(false);
  book.update(book.contacts[0]!.key, { name: "  Bob ", email: " bob@example.org " });
  expect(book.valid).toBe(true);
  expect(await book.save()).toBe(true);
  expect(host.save).toHaveBeenCalledExactlyOnceWith([
    { name: "Bob", email: "bob@example.org" },
    { name: "Ann", email: "ann@example.org" },
  ]);
  expect(book.saved).toBe(true);
  book.remove(book.contacts[1]!.key);
  expect(book.saved).toBe(false);
  book.dispose();
});

test("a failed load or a refused save says why and keeps the draft", async () => {
  host.list.mockReturnValueOnce(err("busy"));
  const book = new MailAddressBook();
  await book.load();
  expect(book.state).toBe("failed");
  expect(book.failure).toBe("busy");
  host.list.mockReturnValue(ok([]));
  await book.load();
  book.add("carol@example.org");
  host.save.mockReturnValue(err("too_large"));
  expect(await book.save()).toBe(false);
  expect(book.failure).toBe("too_large");
  expect(book.saved).toBe(false);
  expect(book.contacts).toHaveLength(1);
  book.dispose();
});
