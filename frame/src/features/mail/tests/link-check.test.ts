import { describe, expect, it } from "vitest";
import { hostInLinkText, linkTextMismatch } from "../lib/link-check";

describe("hostInLinkText", () => {
  it("reads a host from an address or bare domain", () => {
    expect(hostInLinkText("https://www.PayPal.com/login")).toBe("paypal.com");
    expect(hostInLinkText(" example.org ")).toBe("example.org");
    expect(hostInLinkText("shop.example.co.uk/path?x=1")).toBe("shop.example.co.uk");
  });

  it("ignores ordinary words and sentences", () => {
    expect(hostInLinkText("Sign in")).toBeNull();
    expect(hostInLinkText("Click here to verify")).toBeNull();
    expect(hostInLinkText("")).toBeNull();
    expect(hostInLinkText("x".repeat(3000) + ".com")).toBeNull();
  });
});

describe("linkTextMismatch", () => {
  it("never asks for a button or plain-word link", () => {
    expect(linkTextMismatch("Sign in", "https://claude.ai/magic")).toBe(false);
  });

  it("accepts the same host, www and sub-domains", () => {
    expect(linkTextMismatch("paypal.com", "https://www.paypal.com/x")).toBe(false);
    expect(linkTextMismatch("example.com", "https://mail.example.com/")).toBe(false);
    expect(linkTextMismatch("news.example.com", "https://example.com/")).toBe(false);
  });

  it("flags text that names another site", () => {
    expect(linkTextMismatch("paypal.com", "https://evil.example/paypal.com")).toBe(true);
    expect(linkTextMismatch("https://bank.de", "http://bank.de.evil.example/")).toBe(true);
    expect(linkTextMismatch("examplebank.com", "https://bank.com/")).toBe(true);
  });

  it("leaves mail addresses and broken targets to their own paths", () => {
    expect(linkTextMismatch("paypal.com", "mailto:someone@example.org")).toBe(false);
    expect(linkTextMismatch("paypal.com", "not a url")).toBe(true);
  });
});
