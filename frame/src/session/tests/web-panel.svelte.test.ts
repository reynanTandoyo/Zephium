import { beforeEach, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  active: null as string | null,
  windows: true,
  openWeb: vi.fn(),
  closeTool: vi.fn(),
  notice: vi.fn(),
  closeTab: vi.fn(),
  pin: vi.fn(),
  profile: { id: "p1", kind: "regular" } as { id: string; kind: string } | null,
  tabs: [] as { id: string; url: string | null; title: string }[],
}));
vi.mock("../tools.svelte", () => ({
  activeTool: () => host.active,
  openWeb: () => {
    const ok = host.openWeb();
    if (ok) host.active = "web";
    return ok;
  },
  close: () => {
    host.closeTool();
    host.active = null;
  },
}));
vi.mock("../notice.svelte", () => ({ show: host.notice }));
vi.mock("$shared/platform", () => ({
  get IS_WINDOWS() {
    return host.windows;
  },
  IS_MAC: false,
}));
// The generated catalogue is large; the notices only need their words to exist.
vi.mock("$shared/i18n/messages", () => ({
  web_panel_full: () => "full",
  web_panel_unavailable: () => "unavailable",
}));
vi.mock("$domain/tabs", () => ({
  tabs: {
    profile: () => host.profile,
    tabs: () => host.tabs,
    close: host.closeTab,
  },
}));
vi.mock("$domain/web-panels", () => ({
  // The rules themselves are tested with the domain; this keeps their shape.
  panelUrl: (input: string) => {
    try {
      const parsed = new URL(input);
      if (parsed.protocol !== "https:" && parsed.protocol !== "http:") return null;
      parsed.hash = "";
      return parsed.toString();
    } catch {
      return null;
    }
  },
  webPanels: { pin: host.pin },
}));

beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
  host.windows = true;
  host.active = null;
  host.openWeb.mockReturnValue(true);
  host.profile = { id: "p1", kind: "regular" };
  host.tabs = [{ id: "t1", url: "https://chat.example.com/room#x", title: "Chat" }];
});

it("toggling opens a panel, switches to another, and closes the one showing", async () => {
  const panel = await import("../web-panel.svelte");
  expect(panel.toggle("https://a.example/")).toBe(true);
  expect(panel.activeUrl()).toBe("https://a.example/");
  expect(panel.toggle("https://b.example/")).toBe(true);
  expect(panel.activeUrl()).toBe("https://b.example/");
  expect(panel.toggle("https://b.example/")).toBe(true);
  expect(panel.activeUrl()).toBeNull();
  expect(host.closeTool).toHaveBeenCalledOnce();
});

it("a column that cannot open leaves what was showing as it was", async () => {
  const panel = await import("../web-panel.svelte");
  panel.toggle("https://a.example/");
  host.openWeb.mockReturnValue(false);
  expect(panel.toggle("https://b.example/")).toBe(false);
  expect(panel.activeUrl()).toBe("https://a.example/");
});

it("another tool in the column takes the lit panel away", async () => {
  const panel = await import("../web-panel.svelte");
  panel.toggle("https://a.example/");
  host.active = "notes";
  expect(panel.activeUrl()).toBeNull();
});

it("pinning a tab pins its site without the fragment, opens it, and ends the tab", async () => {
  host.pin.mockReturnValue("added");
  const panel = await import("../web-panel.svelte");
  expect(panel.pinTab("t1")).toBe("added");
  expect(host.pin).toHaveBeenCalledWith("p1", "https://chat.example.com/room#x", "Chat");
  expect(panel.activeUrl()).toBe("https://chat.example.com/room");
  expect(host.closeTab).toHaveBeenCalledWith("t1");
});

it("a site that is already pinned is shown, not pinned twice", async () => {
  host.pin.mockReturnValue("exists");
  const panel = await import("../web-panel.svelte");
  expect(panel.pinTab("t1")).toBe("exists");
  expect(host.closeTab).toHaveBeenCalledWith("t1");
});

it("a full list says so and keeps the tab", async () => {
  host.pin.mockReturnValue("full");
  const panel = await import("../web-panel.svelte");
  expect(panel.pinTab("t1")).toBe("full");
  expect(host.notice).toHaveBeenCalledOnce();
  expect(host.closeTab).not.toHaveBeenCalled();
  expect(host.openWeb).not.toHaveBeenCalled();
});

it("a column that cannot open keeps the tab and says so", async () => {
  host.pin.mockReturnValue("added");
  host.openWeb.mockReturnValue(false);
  const panel = await import("../web-panel.svelte");
  panel.pinTab("t1");
  expect(host.closeTab).not.toHaveBeenCalled();
  expect(host.notice).toHaveBeenCalledOnce();
});

it("a private window, a page that is no address and an unknown tab pin nothing", async () => {
  const panel = await import("../web-panel.svelte");
  host.profile = { id: "p1", kind: "incognito" };
  expect(panel.pinTab("t1")).toBe("unavailable");
  host.profile = { id: "p1", kind: "regular" };
  host.tabs = [{ id: "t2", url: "about:blank", title: "" }];
  expect(panel.pinTab("t2")).toBe("invalid");
  expect(panel.pinTab("missing")).toBe("unavailable");
  host.tabs = [{ id: "t3", url: null, title: "" }];
  expect(panel.pinTab("t3")).toBe("unavailable");
  expect(host.pin).not.toHaveBeenCalled();
  expect(host.closeTab).not.toHaveBeenCalled();
});

it("a platform that cannot stand a page over the column pins nothing and says so", async () => {
  host.windows = false;
  host.pin.mockReturnValue("added");
  const panel = await import("../web-panel.svelte");
  expect(panel.pinTab("t1")).toBe("unavailable");
  expect(host.pin).not.toHaveBeenCalled();
  expect(host.closeTab).not.toHaveBeenCalled();
  expect(host.notice).toHaveBeenCalledOnce();
});
