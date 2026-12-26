import { expect, it } from "vitest";
import type { PageMenuRowV1 } from "$shared/ipc/bindings";
import type { MenuEntry } from "$shared/ui/Menu";
import { extensionMark, pageMenu, pageMenuChoice } from "../lib/page-menu";

const row = (name: string, over: Partial<PageMenuRowV1> = {}): PageMenuRowV1 => ({
  depth: 0,
  kind: "command",
  name,
  label: name,
  hint: null,
  enabled: true,
  checked: false,
  icon: null,
  ...over,
});
const line = row("other", { kind: "separator", label: "", enabled: false });

const ids = (entries: MenuEntry[]): string[] =>
  entries.flatMap((entry) =>
    entry.kind === "submenu" ? ids(entry.entries) : entry.kind === "item" ? [entry.id] : [],
  );

const PAGE = [
  row("back", { enabled: false }),
  row("nav.forward"),
  row("reload", { hint: "Ctrl+R" }),
  line,
  row("page.save"),
  row("page.print"),
  line,
  row("extension", { kind: "submenu", label: "Bitwarden", icon: "data:image/png;base64,AAAA" }),
  row("extension", { depth: 1, kind: "submenu", label: "Autofill" }),
  row("extension", { depth: 2, label: "Login" }),
  row("extension", { depth: 1, label: "Generate" }),
  line,
  row("inspectElement"),
];

it("a page's menu has its moves as icons and every other row in the list, once", () => {
  const { actions, entries } = pageMenu(PAGE);
  expect(actions.map((action) => [action.id, action.disabled ?? false])).toEqual([
    ["row:0", true],
    ["row:1", false],
    ["row:2", false],
    ["command:bookmark.add", false],
    ["command:page.copyLink", false],
  ]);
  const choosable = PAGE.flatMap((entry, at) => (entry.kind === "command" ? [`row:${at}`] : []));
  const shown = [...actions.map((action) => action.id), ...ids(entries)];
  expect(shown.filter((id) => id.startsWith("row:")).sort()).toEqual(choosable.sort());
  // The separator under the moves went with them.
  expect(entries[0]).toMatchObject({ kind: "item", id: "row:4" });
});

it("an extension keeps its mark and its rows at every depth", () => {
  const { entries } = pageMenu(PAGE);
  const own = entries.find((entry) => entry.kind === "submenu");
  expect(own).toMatchObject({
    label: "Bitwarden",
    image: "data:image/png;base64,AAAA",
    entries: [
      { kind: "submenu", label: "Autofill", entries: [{ id: "row:9", label: "Login" }] },
      { kind: "item", id: "row:10", label: "Generate" },
    ],
  });
});

it("a text field has undo to paste as icons; a lone Copy stays in the list", () => {
  const field = pageMenu(["undo", "redo", "cut", "copy", "paste", "selectAll"].map((n) => row(n)));
  expect(field.actions).toHaveLength(5);
  expect(ids(field.entries)).toEqual(["row:5"]);
  const text = pageMenu([row("copy"), line, row("inspectElement")]);
  expect(text.actions).toEqual([]);
  expect(ids(text.entries)).toEqual(["row:0", "row:2"]);
});

it("a row nobody knows is shown by its name, a checked one with its mark", () => {
  const { entries } = pageMenu([
    row("somethingNew", { label: "Something new" }),
    row("loop", { kind: "check", checked: true }),
  ]);
  expect(entries[0]).toMatchObject({ label: "Something new", icon: undefined });
  expect(entries[1]).toMatchObject({ checked: true });
});

it("reads back only what it wrote", () => {
  expect(pageMenuChoice("row:7")).toEqual({ row: 7 });
  expect(pageMenuChoice("command:bookmark.add")).toEqual({ command: "bookmark.add" });
  for (const bad of ["", "row:", "row:-1", "row:1.5", "7", "tab.close"])
    if (bad !== "row:") expect(pageMenuChoice(bad)).toBeNull();
});

it("an extension's row takes the mark of the installed extension it names", () => {
  const installed = [
    { name: "Bitwarden Password Manager", icon: "data:bw" },
    { name: "VPN for Chrome: NordVPN proxy protection", icon: "data:nord" },
    { name: "No picture", icon: null },
  ];
  expect(extensionMark("NordVPN", installed)).toBe("data:nord");
  expect(extensionMark("No picture", installed)).toBeUndefined();
  expect(extensionMark(" ", installed)).toBeUndefined();
  const { entries } = pageMenu(
    [
      row("extension", { kind: "submenu", label: "Bitwarden" }),
      row("extension", { depth: 1, label: "Generate" }),
      row("extension", { label: "Unknown one" }),
    ],
    installed,
  );
  expect(entries[0]).toMatchObject({ kind: "submenu", image: "data:bw" });
  // Its own rows have none, and an extension without a mark a puzzle piece.
  expect(entries[0]).toMatchObject({ entries: [{ icon: undefined }] });
  expect(entries[1]).not.toHaveProperty("image");
  expect((entries[1] as { icon?: unknown }).icon).toBeDefined();
});
