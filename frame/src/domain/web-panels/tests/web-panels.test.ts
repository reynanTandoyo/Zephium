import { describe, expect, it } from "vitest";
import {
  MAX_PANELS,
  MAX_STORED_CHARS,
  MAX_TITLE_CHARS,
  MAX_URL_CHARS,
  panelTitle,
  panelUrl,
  panelsKey,
  parsePanels,
  pinPanel,
  serializePanels,
  unpinPanel,
  type PanelEntry,
} from "../web-panels";
import { remembered_allowed } from "./remembered-rules";

const entry = (n: number): PanelEntry => ({ url: `https://site${n}.example/`, title: `Site ${n}` });

describe("web panel keys and addresses", () => {
  it("keys a profile's list in the characters a remembered key may use", () => {
    const key = panelsKey("0f3c9e1a-77d2-4c1b-8d1e-aa11bb22cc33");
    expect(key).toBe("zephium.webpanels.v1:0f3c9e1a-77d2-4c1b-8d1e-aa11bb22cc33");
    expect(key.length).toBeLessThanOrEqual(64);
    expect(/^[a-z0-9._:-]+$/.test(key)).toBe(true);
    const odd = panelsKey("Profile/One With Spaces_ÄÖ".repeat(5));
    expect(odd.length).toBeLessThanOrEqual(64);
    expect(/^[a-z0-9._:-]+$/.test(odd)).toBe(true);
    expect(panelsKey("a")).not.toBe(panelsKey("b"));
  });

  it("accepts ordinary web addresses and drops the fragment", () => {
    expect(panelUrl("https://example.com/chat#room")).toBe("https://example.com/chat");
    expect(panelUrl("  http://example.com/  ")).toBe("http://example.com/");
  });

  it("refuses anything that is not an ordinary, bounded web address", () => {
    for (const refused of [
      "",
      "javascript:alert(1)",
      "file:///c:/secret",
      "chrome-extension://abc/x.html",
      "about:blank",
      "https://user:pass@example.com/",
      "not a url",
      `https://example.com/${"a".repeat(MAX_URL_CHARS)}`,
    ]) {
      expect(panelUrl(refused), refused).toBeNull();
    }
  });

  it("titles a panel with printable text, bounded, or its host", () => {
    expect(panelTitle("  A\u0007  tidy\n title ", "https://example.com/")).toBe("A tidy title");
    expect(panelTitle("", "https://chat.example.com/x")).toBe("chat.example.com");
    expect(Array.from(panelTitle("x".repeat(500), "https://example.com/")).length).toBe(
      MAX_TITLE_CHARS,
    );
  });
});

describe("pinning", () => {
  it("adds a site last, once", () => {
    let list: PanelEntry[] = [];
    const first = pinPanel(list, "https://a.example/", "A");
    expect(first.result).toBe("added");
    list = first.list;
    const again = pinPanel(list, "https://a.example/#other", "A again");
    expect(again.result).toBe("exists");
    expect(again.list).toEqual(list);
    list = pinPanel(list, "https://b.example/", "B").list;
    expect(list.map((e) => e.url)).toEqual(["https://a.example/", "https://b.example/"]);
  });

  it("is full at the bound and refuses a bad address", () => {
    let list: PanelEntry[] = [];
    for (let n = 0; n < MAX_PANELS; n++) list = pinPanel(list, entry(n).url, entry(n).title).list;
    expect(list).toHaveLength(MAX_PANELS);
    expect(pinPanel(list, "https://extra.example/", "Extra").result).toBe("full");
    expect(pinPanel(list, "javascript:1", "x").result).toBe("invalid");
    expect(list).toHaveLength(MAX_PANELS);
  });

  it("unpins by address", () => {
    const list = [entry(1), entry(2), entry(3)];
    expect(unpinPanel(list, entry(2).url).map((e) => e.url)).toEqual([entry(1).url, entry(3).url]);
    expect(unpinPanel(list, "https://nope.example/")).toEqual(list);
  });
});

describe("persistence", () => {
  it("round-trips a list through the stored text", () => {
    const list = [entry(1), entry(2)];
    expect(parsePanels(serializePanels(list))).toEqual(list);
  });

  it("stores the fullest possible list within Rust's bound on a remembered value", () => {
    const wide = Array.from({ length: MAX_PANELS }, (_, n) => ({
      url: `https://site${n}.example/${"p".repeat(MAX_URL_CHARS - 30)}`,
      title: "é".repeat(MAX_TITLE_CHARS),
    }));
    const text = serializePanels(wide);
    expect(text.length).toBeLessThanOrEqual(MAX_STORED_CHARS);
    expect(remembered_allowed(JSON.stringify({ [panelsKey("p")]: text }))).toBe(true);
    expect(parsePanels(text).length).toBeGreaterThan(0);
  });

  it("reads nothing from a broken or hostile stored value", () => {
    for (const raw of [
      null,
      undefined,
      "",
      "not json",
      "{}",
      "42",
      '"text"',
      '[["javascript:alert(1)","x"]]',
      "[[1,2]]",
      '[["https://a.example/"]]',
      "[null,[],{}]",
    ]) {
      expect(parsePanels(raw as string | null | undefined), String(raw)).toEqual([]);
    }
  });

  it("keeps only the usable entries, once each, up to the bound", () => {
    const rows = [
      ["https://a.example/", "A"],
      ["https://a.example/", "A twice"],
      ["javascript:1", "bad"],
      ...Array.from({ length: 20 }, (_, n) => [entry(n + 10).url, entry(n).title]),
    ];
    const parsed = parsePanels(JSON.stringify(rows));
    expect(parsed).toHaveLength(MAX_PANELS);
    expect(parsed[0]).toEqual({ url: "https://a.example/", title: "A" });
    expect(new Set(parsed.map((e) => e.url)).size).toBe(MAX_PANELS);
  });
});
