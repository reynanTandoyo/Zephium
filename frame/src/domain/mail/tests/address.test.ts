import { expect, test } from "vitest";
import { displayName } from "../address";

const address = (name: string | null) => ({ name, email: "jane@example.org" });

test("a name wrapped in single quotes, as Outlook sends it, shows without them", () => {
  expect(displayName(address("'Johannes Götte'"))).toBe("Johannes Götte");
  expect(displayName(address("  'Dewei Deng' "))).toBe("Dewei Deng");
});

test("quotes inside a name, or only on one side, are kept", () => {
  expect(displayName(address("Conan O'Brien"))).toBe("Conan O'Brien");
  expect(displayName(address("'Bob"))).toBe("'Bob");
});

test("no name, an empty name or bare quotes fall back to the address", () => {
  expect(displayName(address(null))).toBe("jane@example.org");
  expect(displayName(address("  "))).toBe("jane@example.org");
  expect(displayName(address("''"))).toBe("jane@example.org");
  expect(displayName(undefined)).toBe("");
});
