import { describe, expect, it } from "vitest";
import { chromeStoreListingId, edgeStoreSearchUrl, isChromeStoreListing } from "../store-listing";

const id = "aeblfdkhhhdcdjpifhhbdiojplfjncoa";
const edgeId = "abcdefghijklmnopabcdefghijklmnop";
const edgeSearch = "https://chromewebstore.google.com/search/";
const edgePage = `https://microsoftedge.microsoft.com/addons/detail/keepa-amazon-price-tracker/${edgeId}`;
const keepaTitle = "Keepa - Amazon Price Tracker - Microsoft Edge Addons";

describe("Chrome Web Store entry point", () => {
  it("recognizes current and legacy listing URLs without trusting lookalike origins", () => {
    expect(
      isChromeStoreListing(`https://chromewebstore.google.com/detail/1password/${id}?hl=en`),
    ).toBe(true);
    expect(isChromeStoreListing(`https://chrome.google.com/webstore/detail/${id}`)).toBe(true);
    for (const url of [
      `http://chromewebstore.google.com/detail/${id}`,
      `https://chromewebstore.google.com.evil.test/detail/${id}`,
      `https://user@chromewebstore.google.com/detail/${id}`,
      `https://chromewebstore.google.com:8443/detail/${id}`,
      `https://chromewebstore.google.com/detail/${id.slice(1)}`,
    ]) {
      expect(isChromeStoreListing(url)).toBe(false);
    }
  });
});

it("names the listed extension", () => {
  expect(chromeStoreListingId(`https://chromewebstore.google.com/detail/name/${id}?hl=en`)).toBe(
    id,
  );
  expect(chromeStoreListingId("https://chromewebstore.google.com/")).toBeNull();
});

describe("Edge add-on store search", () => {
  it("searches the Chrome Web Store for the name in the Keepa title", () => {
    expect(edgeStoreSearchUrl(edgePage, keepaTitle)).toBe(
      `${edgeSearch}${encodeURIComponent("Keepa - Amazon Price Tracker")}`,
    );
    expect(edgeStoreSearchUrl(edgePage, `  ${keepaTitle}  `)).toBe(
      `${edgeSearch}${encodeURIComponent("Keepa - Amazon Price Tracker")}`,
    );
  });

  it("falls back to the slug when the title has no Edge suffix", () => {
    expect(edgeStoreSearchUrl(edgePage, "Keepa")).toBe(
      `${edgeSearch}keepa%20amazon%20price%20tracker`,
    );
    expect(edgeStoreSearchUrl(edgePage, "")).toBe(`${edgeSearch}keepa%20amazon%20price%20tracker`);
    expect(edgeStoreSearchUrl(edgePage, " - Microsoft Edge Addons")).toBe(
      `${edgeSearch}keepa%20amazon%20price%20tracker`,
    );
  });

  it("accepts an add-on page without a slug only with a usable title", () => {
    const bare = `https://microsoftedge.microsoft.com/addons/detail/${edgeId}`;
    expect(edgeStoreSearchUrl(bare, keepaTitle)).toBe(
      `${edgeSearch}${encodeURIComponent("Keepa - Amazon Price Tracker")}`,
    );
    expect(edgeStoreSearchUrl(bare, "Keepa")).toBeNull();
    expect(edgeStoreSearchUrl(bare, "")).toBeNull();
  });

  it("refuses lookalike hosts and userinfo or ports", () => {
    for (const url of [
      `https://microsoftedge.microsoft.com.evil.test/addons/detail/keepa/${edgeId}`,
      `https://evil.microsoftedge.microsoft.com/addons/detail/keepa/${edgeId}`,
      `https://user@microsoftedge.microsoft.com/addons/detail/keepa/${edgeId}`,
      `https://microsoftedge.microsoft.com:8443/addons/detail/keepa/${edgeId}`,
    ]) {
      expect(edgeStoreSearchUrl(url, keepaTitle)).toBeNull();
    }
  });

  it("refuses plain http", () => {
    expect(
      edgeStoreSearchUrl(
        `http://microsoftedge.microsoft.com/addons/detail/keepa/${edgeId}`,
        keepaTitle,
      ),
    ).toBeNull();
  });

  it("refuses other paths and malformed ids", () => {
    for (const path of [
      `/addons/detail/keepa/${edgeId}/extra`,
      `/addons/keepa/${edgeId}`,
      `/addons/detail/keepa/${edgeId}/`,
      `/addons/detail/keepa/${edgeId.slice(1)}`,
      `/addons/detail/keepa/${edgeId.slice(0, 31)}q`,
      "/",
    ]) {
      expect(
        edgeStoreSearchUrl(`https://microsoftedge.microsoft.com${path}`, keepaTitle),
      ).toBeNull();
    }
    expect(edgeStoreSearchUrl("not a url", keepaTitle)).toBeNull();
  });

  it("cuts a long name to 100 characters without splitting a character", () => {
    const long = `${"A".repeat(150)} - Microsoft Edge Addons`;
    expect(edgeStoreSearchUrl(edgePage, long)).toBe(`${edgeSearch}${"A".repeat(100)}`);
    const emoji = `${"a".repeat(99)}😀b - Microsoft Edge Addons`;
    expect(edgeStoreSearchUrl(edgePage, emoji)).toBe(
      `${edgeSearch}${encodeURIComponent(`${"a".repeat(99)}😀`)}`,
    );
  });

  it("returns null for an empty name", () => {
    const dashes = `https://microsoftedge.microsoft.com/addons/detail/---/${edgeId}`;
    expect(edgeStoreSearchUrl(dashes, "")).toBeNull();
    expect(edgeStoreSearchUrl(dashes, "   ")).toBeNull();
  });
});
