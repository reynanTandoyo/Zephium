import { describe, expect, it } from "vitest";
import type { SidebarNodeView, SplitGroupView, TabView } from "$shared/ipc/bindings";
import { collapsedSidebarUnits, sidebarDisplayUnits, sidebarTree } from "../lib/sidebar-model";

function tab(id: string): TabView {
  return {
    id,
    projection_revision: id.padStart(32, "0"),
    title: `Tab ${id}`,
    url: `https://${id}.example/`,
    loading: false,
    can_go_back: false,
    can_go_forward: false,
    icon: null,
  };
}

function tabNode(
  id: string,
  section: SidebarNodeView["section"] = "today",
  parent_id: string | null = null,
): SidebarNodeView {
  return { id, parent_id, section, kind: { type: "tab", tab_id: id } };
}

describe("authoritative sidebar model", () => {
  it("preserves native section, pre-order, and folder depth", () => {
    const nodes: SidebarNodeView[] = [
      { id: "f", parent_id: null, section: "pinned", kind: { type: "folder", name: "Work" } },
      tabNode("a", "pinned", "f"),
      tabNode("b"),
    ];
    const tree = sidebarTree(nodes, [tab("a"), tab("b")]);

    expect(tree.pinned.map((entry) => [entry.kind, entry.depth])).toEqual([
      ["folder", 0],
      ["tab", 1],
    ]);
    expect(tree.today.map((entry) => entry.key)).toEqual(["tab:b"]);
  });

  it("rejects malformed links while retaining one fallback row per authoritative tab", () => {
    const nodes: SidebarNodeView[] = [
      tabNode("a", "pinned", "missing"),
      tabNode("a"),
      tabNode("a"),
    ];
    const tree = sidebarTree(nodes, [tab("a"), tab("b")]);
    const ids = Object.values(tree)
      .flat()
      .filter((entry) => entry.kind === "tab")
      .map((entry) => (entry.kind === "tab" ? entry.tab.id : ""));

    expect(ids.sort()).toEqual(["a", "b"]);
  });

  it("groups a valid same-section split once in native member order", () => {
    const tree = sidebarTree(
      [tabNode("a"), tabNode("b"), tabNode("c")],
      [tab("a"), tab("b"), tab("c")],
    );
    const split: SplitGroupView = { members: ["b", "a"] };
    const units = sidebarDisplayUnits("today", tree.today, split);

    expect(units.map((unit) => unit.kind)).toEqual(["split", "tab"]);
    const group = units[0];
    expect(group?.kind === "split" ? group.tabs.map((entry) => entry.tab.id) : []).toEqual([
      "b",
      "a",
    ]);
  });

  it("keeps members of a split in their own folders, so folding one hides only its rows", () => {
    const nodes: SidebarNodeView[] = [
      { id: "left", parent_id: null, section: "today", kind: { type: "folder", name: "Left" } },
      tabNode("a", "today", "left"),
      { id: "right", parent_id: null, section: "today", kind: { type: "folder", name: "Right" } },
      tabNode("b", "today", "right"),
    ];
    const tree = sidebarTree(nodes, [tab("a"), tab("b")]);
    const units = sidebarDisplayUnits("today", tree.today, { members: ["a", "b"] });

    // One split row lives in one place in the tree; these members do not share one.
    expect(units.map((unit) => unit.kind)).toEqual(["folder", "tab", "folder", "tab"]);
    // Folding Left hides its own tab only, never the one that lives in Right.
    expect([...collapsedSidebarUnits(units, new Set(["folder:left"]), null)]).toEqual(["tab:a"]);
  });

  it("fails a cross-section or unknown split back to independent rows", () => {
    const tree = sidebarTree([tabNode("a", "pinned"), tabNode("b")], [tab("a"), tab("b")]);
    expect(
      sidebarDisplayUnits("today", tree.today, { members: ["a", "b"] }).map((unit) => unit.kind),
    ).toEqual(["tab"]);
  });

  it("draws a split inside a group as one row at the group's depth", () => {
    const nodes: SidebarNodeView[] = [
      tabNode("a"),
      { id: "G", parent_id: null, section: "today", kind: { type: "folder", name: "Research" } },
      tabNode("b", "today", "G"),
      tabNode("c", "today", "G"),
    ];
    const tree = sidebarTree(nodes, [tab("a"), tab("b"), tab("c")]);
    const units = sidebarDisplayUnits("today", tree.today, { members: ["b", "c"] });

    expect(units.map((unit) => unit.kind)).toEqual(["tab", "folder", "split"]);
    const split = units[2];
    expect(split?.kind === "split" ? split.depth : null).toBe(1);
    expect(split?.kind === "split" ? split.tabs.map((entry) => entry.tab.id) : []).toEqual([
      "b",
      "c",
    ]);
  });

  it("keeps a split whose member sits outside the group as independent rows", () => {
    const nodes: SidebarNodeView[] = [
      { id: "G", parent_id: null, section: "today", kind: { type: "folder", name: "Research" } },
      tabNode("b", "today", "G"),
      tabNode("c"),
    ];
    const tree = sidebarTree(nodes, [tab("b"), tab("c")]);
    expect(
      sidebarDisplayUnits("today", tree.today, { members: ["b", "c"] }).map((unit) => unit.kind),
    ).toEqual(["folder", "tab", "tab"]);
  });
});
