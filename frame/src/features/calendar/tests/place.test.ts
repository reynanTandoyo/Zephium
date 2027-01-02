import { expect, test } from "vitest";
import { MAX_PLACE_URL_BYTES, placeLink } from "../lib/place";

const MAPS_PREFIX = "https://www.google.com/maps/search/?api=1&query=";

test("turns a street address into a Google Maps search link", () => {
  const link = placeLink("  Hotel Adlon, Unter den Linden 77, 10117 Berlin  ");
  expect(link).toEqual({
    kind: "maps",
    url: `${MAPS_PREFIX}${encodeURIComponent("Hotel Adlon, Unter den Linden 77, 10117 Berlin")}`,
  });
});

test("encodes umlauts, line breaks, ampersands, and hashes", () => {
  const link = placeLink("Bäckerei & Café #3\nMünchner Straße 12\r\n80331 München");
  expect(link).toEqual({
    kind: "maps",
    url: `${MAPS_PREFIX}${encodeURIComponent("Bäckerei & Café #3 Münchner Straße 12 80331 München")}`,
  });
  expect(link?.url).toContain("%26");
  expect(link?.url).toContain("%23");
  expect(link?.url).not.toContain("\n");
  expect(link?.url).not.toContain("\r");
});

test("keeps a single https address as a direct link", () => {
  expect(placeLink("  https://maps.app.goo.gl/abc123  ")).toEqual({
    kind: "link",
    url: "https://maps.app.goo.gl/abc123",
  });
});

test("returns null for empty text and online-meeting-only labels", () => {
  for (const text of [
    "",
    "   ",
    "Microsoft Teams Meeting",
    "Microsoft Teams",
    "Teams",
    "Microsoft Teams-Besprechung",
    "Zoom",
    "Zoom Meeting",
    "Google Meet",
    "Webex Meeting",
    "Online",
  ]) {
    expect(placeLink(text), JSON.stringify(text)).toBeNull();
  }
});

test("bounds very long text to MAX_PLACE_URL_BYTES without splitting a character", () => {
  const longText = `${"ä".repeat(400)} ${"🏨".repeat(200)}`;
  const link = placeLink(longText);
  expect(link?.kind).toBe("maps");
  const url = link!.url;
  expect(new TextEncoder().encode(url).length).toBeLessThanOrEqual(MAX_PLACE_URL_BYTES);
  const query = url.slice(MAPS_PREFIX.length);
  expect(() => decodeURIComponent(query)).not.toThrow();
  expect(longText.startsWith(decodeURIComponent(query))).toBe(true);
});

test("half a character in a location is left out instead of throwing", () => {
  expect(placeLink("Alte \uD83D Oper")?.url).toBe(`${MAPS_PREFIX}Alte%20%20Oper`);
});
