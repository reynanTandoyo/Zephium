import { expect, test } from "vitest";
import { AVATAR_HUES, senderHue, senderInitials } from "../lib/sender";

test("initials come from the first and last word of the name (T-799)", () => {
  expect(senderInitials({ name: "Mihai Bleiziffer", email: "m@example.org" })).toBe("MB");
  expect(senderInitials({ name: "Ann Marie Example", email: "a@example.org" })).toBe("AE");
  expect(senderInitials({ name: "Bleiziffer, Mihai", email: "m@example.org" })).toBe("BM");
  expect(senderInitials({ name: "Ölçer", email: "o@example.org" })).toBe("Ö");
  expect(senderInitials({ name: "  ", email: "torsten.berg@example.de" })).toBe("TB");
});

test("a bare address gives the words before the @, and nothing usable gives a mark", () => {
  expect(senderInitials({ name: null, email: "mihai.bleiziffer@example.org" })).toBe("MB");
  expect(senderInitials({ name: null, email: "info@example.org" })).toBe("I");
  expect(senderInitials({ name: '"<>"', email: "" })).toBe("?");
  expect(senderInitials(undefined)).toBe("?");
});

test("one address keeps one hue, whatever its case, inside the token range", () => {
  const hue = senderHue({ name: "Ann", email: "Ann@Example.org" });
  expect(senderHue({ name: null, email: "ann@example.org " })).toBe(hue);
  for (const email of ["a@x", "b@x", "someone.long@example.org", ""]) {
    const value = senderHue({ name: null, email });
    expect(Number.isInteger(value)).toBe(true);
    expect(value).toBeGreaterThanOrEqual(0);
    expect(value).toBeLessThan(AVATAR_HUES);
  }
  expect(senderHue(undefined)).toBe(senderHue({ name: null, email: "" }));
});
