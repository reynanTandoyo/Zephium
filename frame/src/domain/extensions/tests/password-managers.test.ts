import { describe, expect, it } from "vitest";
import { chromeStoreListingId } from "../store-listing";
import { PASSWORD_MANAGERS, isPasswordManager, passwordManagerListing } from "../password-managers";

describe("password manager list", () => {
  it("has 11 unique entries with store-shaped ids", () => {
    expect(PASSWORD_MANAGERS).toHaveLength(11);
    expect(new Set(PASSWORD_MANAGERS.map((m) => m.id)).size).toBe(11);
    for (const { id } of PASSWORD_MANAGERS) expect(id).toMatch(/^[a-p]{32}$/);
  });

  it("builds listing URLs the store recognizer accepts", () => {
    for (const { id } of PASSWORD_MANAGERS) {
      expect(chromeStoreListingId(passwordManagerListing(id))).toBe(id);
    }
  });

  it("recognizes only listed ids", () => {
    expect(isPasswordManager(PASSWORD_MANAGERS[0].id)).toBe(true);
    expect(isPasswordManager("a".repeat(32))).toBe(false);
  });
});
