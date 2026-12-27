import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SidebarNodeView, TabView } from "$shared/ipc/bindings";
import { essentials } from "../index";

// The projected tabs and nodes are the only input `list` reads; the test
// supplies them directly instead of running native's projection.
const view = vi.hoisted(() => ({ tabs: [] as unknown[], nodes: [] as unknown[] }));
vi.mock("../tabs.svelte", () => ({
  tabs: () => view.tabs,
  sidebarNodes: () => view.nodes,
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

function tab(id: string, extra: Partial<TabView> = {}): TabView {
  return {
    id,
    projection_revision: "rev",
    title: `Title ${id}`,
    url: `https://${id}.example/`,
    loading: false,
    can_go_back: false,
    can_go_forward: false,
    icon: null,
    ...extra,
  };
}

function node(
  id: string,
  tabId: string,
  section: SidebarNodeView["section"] = "favorites",
): SidebarNodeView {
  return { id, parent_id: null, section, kind: { type: "tab", tab_id: tabId } };
}

beforeEach(() => {
  view.tabs = [];
  view.nodes = [];
  essentials.closeEdit();
});

describe("essentials list", () => {
  it("keeps native's order, leaves out other sections, and prefers the own name", () => {
    view.tabs = [
      tab("b", {
        title: "Last video",
        url: "https://www.youtube.com/watch?v=x",
        essential: { start_url: "https://www.youtube.com/", name: "Video" },
      }),
      tab("a", { title: "Docs" }),
      tab("c", { title: "Open page" }),
      tab("d", {
        title: "Named empty",
        essential: { start_url: "https://d.example/", name: "" },
      }),
    ];
    view.nodes = [node("na", "a"), node("nc", "c", "today"), node("nb", "b"), node("nd", "d")];

    expect(essentials.list()).toEqual([
      {
        id: "a",
        icon: null,
        name: "Docs",
        startUrl: "https://a.example/",
        url: "https://a.example/",
      },
      {
        id: "b",
        icon: null,
        name: "Video",
        startUrl: "https://www.youtube.com/",
        url: "https://www.youtube.com/watch?v=x",
      },
      {
        id: "d",
        icon: null,
        name: "Named empty",
        startUrl: "https://d.example/",
        url: "https://d.example/",
      },
    ]);
  });
});

describe("essentials edit request", () => {
  it("opens the edit of one Essential and closes it again", () => {
    expect(essentials.editing()).toBeNull();

    essentials.openEdit("a");
    expect(essentials.editing()).toBe("a");

    essentials.openEdit("b");
    expect(essentials.editing()).toBe("b");

    essentials.closeEdit();
    expect(essentials.editing()).toBeNull();
  });
});
