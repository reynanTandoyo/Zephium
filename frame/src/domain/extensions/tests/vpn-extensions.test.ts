import { describe, expect, it } from "vitest";
import { VPN_EXTENSIONS, isVpnExtension, vpnExtensionListing } from "../vpn-extensions";

describe("VPN extensions catalog", () => {
  it("lists unique 32-char Chrome Web Store ids", () => {
    const ids = VPN_EXTENSIONS.map((vpn) => vpn.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of ids) {
      expect(id).toMatch(/^[a-p]{32}$/);
      expect(isVpnExtension(id)).toBe(true);
      expect(vpnExtensionListing(id)).toBe(`https://chromewebstore.google.com/detail/${id}`);
    }
  });

  it("rejects unknown ids", () => {
    expect(isVpnExtension("unknown")).toBe(false);
  });
});
