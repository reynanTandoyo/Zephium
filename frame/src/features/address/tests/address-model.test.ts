import { describe, expect, it } from "vitest";
import { addressSecurity, editingAddress, hasSite, restingAddress } from "../lib/address-model";

describe("address presentation", () => {
  it("shows only the host while browser chrome is at rest", () => {
    expect(restingAddress("https://docs.example.com:8443/guide?q=1#top")).toBe(
      "docs.example.com:8443",
    );
  });

  it("preserves the complete authoritative URL only for explicit editing", () => {
    const url = "https://example.com/path?q=1";
    expect(editingAddress(url)).toBe(url);
  });

  it("names an extension's own page by the name native gives it, behind its scheme (T-778)", () => {
    const popout = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html";
    expect(restingAddress(popout, "Bitwarden")).toBe("chrome-extension://Bitwarden");
    // An extension named like a site can never pass for that site.
    expect(restingAddress(popout, "accounts.google.com")).toBe(
      "chrome-extension://accounts.google.com",
    );
    // No name yet: the id, as before.
    expect(restingAddress(popout)).toBe("nngceckbapebfimnlniiiahkandclblb");
    expect(restingAddress(popout, null)).toBe("nngceckbapebfimnlniiiahkandclblb");
    expect(restingAddress(popout, "")).toBe("nngceckbapebfimnlniiiahkandclblb");
    // A name never replaces a web page's host, and never rescues a bad address.
    expect(restingAddress("https://example.com/", "Bitwarden")).toBe("example.com");
    expect(restingAddress("not a url", "Bitwarden")).toBe("");
    expect(restingAddress(null, "Bitwarden")).toBe("");
  });

  it("fails closed for absent or invalid authoritative URLs", () => {
    expect(restingAddress(null)).toBe("");
    expect(restingAddress("not a url")).toBe("");
  });

  it("never shows a page under a certificate exception as secure", () => {
    expect(addressSecurity("https://nas.local/")).toBe("secure");
    expect(addressSecurity("https://nas.local/", true)).toBe("untrusted");
    expect(addressSecurity("http://nas.local/", true)).toBe("insecure");
    expect(addressSecurity("about:blank", true)).toBe("none");
  });

  it("shows plain http or ws to this computer as none, never as secure (T-1557)", () => {
    expect(addressSecurity("http://localhost/")).toBe("none");
    expect(addressSecurity("http://localhost:3000/app")).toBe("none");
    expect(addressSecurity("http://a.localhost/")).toBe("none");
    expect(addressSecurity("http://127.0.0.1/")).toBe("none");
    expect(addressSecurity("http://127.1.2.3:8080/")).toBe("none");
    expect(addressSecurity("http://[::1]:8080/")).toBe("none");
    expect(addressSecurity("ws://localhost:9000/")).toBe("none");
  });

  it("keeps plain http or ws to any other host insecure (T-1557)", () => {
    expect(addressSecurity("http://localhost.example.com/")).toBe("insecure");
    expect(addressSecurity("http://127.0.0.1.example.com/")).toBe("insecure");
    expect(addressSecurity("http://notlocalhost/")).toBe("insecure");
    expect(addressSecurity("http://192.168.0.1/")).toBe("insecure");
    expect(addressSecurity("http://10.0.0.1/")).toBe("insecure");
    expect(addressSecurity("ws://192.168.0.1:9000/")).toBe("insecure");
  });

  it("gives every web address a site, this computer included (T-1570)", () => {
    expect(hasSite("http://localhost:3000/")).toBe(true);
    expect(hasSite("https://example.com/")).toBe(true);
    expect(hasSite("ws://localhost:9000/")).toBe(true);
    expect(hasSite("wss://example.com/socket")).toBe(true);
  });

  it("gives a page with no web address no site, and never rescues a bad one (T-1570)", () => {
    expect(hasSite("about:blank")).toBe(false);
    expect(hasSite("chrome-extension://abc/")).toBe(false);
    expect(hasSite("")).toBe(false);
    expect(hasSite(null)).toBe(false);
    expect(hasSite("not a url")).toBe(false);
  });
});
