import { afterEach, describe, expect, it } from "vitest";
import { PASSWORD_MANAGERS } from "$domain/extensions";
import { choose, chosen, reset } from "../lib/passwords.svelte";

afterEach(reset);

describe("setup password manager choice", () => {
  const bitwarden = PASSWORD_MANAGERS[0].id;

  it("starts with nothing chosen", () => {
    expect(chosen()).toBeNull();
  });

  it("remembers a listed manager and lets it be cleared", () => {
    choose(bitwarden);
    expect(chosen()).toBe(bitwarden);
    choose(null);
    expect(chosen()).toBeNull();
  });

  it("ignores an id that is not listed", () => {
    choose(bitwarden);
    choose("a".repeat(32));
    choose("");
    expect(chosen()).toBe(bitwarden);
  });

  it("resets", () => {
    choose(bitwarden);
    reset();
    expect(chosen()).toBeNull();
  });
});
