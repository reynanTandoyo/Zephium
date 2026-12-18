import { afterEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type { UserscriptProblemV1, UserscriptViewV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import UserScripts from "../components/UserScripts.svelte";

const native = vi.hoisted(() => ({
  scripts: [] as UserscriptViewV1[],
  problem: null as UserscriptProblemV1 | null,
  enable: vi.fn(),
  remove: vi.fn(),
  save: vi.fn(),
}));

const view = () => ({ scripts: native.scripts, problem: native.problem });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    userscriptsList: async () => view(),
    userscriptsSource: async () => "// ==UserScript==\n// @name Dark\n// ==/UserScript==\n",
    userscriptsEnable: async (_p: string, id: string, enabled: boolean) => {
      native.enable(id, enabled);
      native.scripts = native.scripts.map((row) => (row.id === id ? { ...row, enabled } : row));
      return view();
    },
    userscriptsDelete: async (_p: string, id: string) => {
      native.remove(id);
      native.scripts = native.scripts.filter((row) => row.id !== id);
      return view();
    },
    userscriptsSave: async (_p: string, id: string | null, source: string) => {
      native.save(id, source);
      return view();
    },
  });
});
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "p1", name: "Alex", kind: "default" }) },
}));

const script = (patch: Partial<UserscriptViewV1>): UserscriptViewV1 => ({
  id: "s1",
  name: "Dark mode",
  description: null,
  version: "1.0",
  enabled: true,
  matches: ["https://example.com/*"],
  at_start: false,
  runs: true,
  unsupported_grants: [],
  bytes: 120,
  ...patch,
});

afterEach(() => {
  native.problem = null;
  vi.clearAllMocks();
});

test("user scripts list with their sites, switch and go", async () => {
  native.scripts = [
    script({}),
    script({ id: "s2", name: "Tidy", enabled: false, unsupported_grants: ["GM_xmlhttpRequest"] }),
  ];
  await page.viewport(640, 480);
  const screen = await render(UserScripts);
  await expect
    .element(screen.getByRole("switch", { name: m.userscripts_toggle({ name: "Dark mode" }) }))
    .toBeVisible();
  await expect
    .element(
      screen.getByText(m.userscripts_unsupported({ names: "GM_xmlhttpRequest" }), { exact: false }),
    )
    .toBeVisible();
  await screen.getByRole("switch", { name: m.userscripts_toggle({ name: "Tidy" }) }).click();
  expect(native.enable).toHaveBeenCalledWith("s2", true);
  await screen.getByRole("button", { name: m.userscripts_remove({ name: "Dark mode" }) }).click();
  expect(native.remove).toHaveBeenCalledWith("s1");
  await expect
    .element(screen.getByRole("switch", { name: m.userscripts_toggle({ name: "Dark mode" }) }))
    .not.toBeInTheDocument();
});

test("a new script opens an editor with a header and saves its text", async () => {
  native.scripts = [];
  await page.viewport(640, 640);
  const screen = await render(UserScripts);
  await expect.element(screen.getByText(m.userscripts_empty())).toBeVisible();
  await screen.getByRole("button", { name: m.userscripts_add() }).click();
  const editor = screen.getByRole("textbox", { name: m.userscripts_source() });
  await expect.element(editor).toHaveValue(expect.stringContaining("==UserScript=="));
  await screen.getByRole("button", { name: m.userscripts_save() }).click();
  expect(native.save).toHaveBeenCalledWith(null, expect.stringContaining("@match"));
});

test("a refused script keeps the editor open and says why", async () => {
  native.scripts = [];
  native.problem = "missing_matches";
  await page.viewport(640, 640);
  const screen = await render(UserScripts);
  await expect.element(screen.getByText(m.userscripts_problem_missing_matches())).toBeVisible();
  await screen.getByRole("button", { name: m.userscripts_add() }).click();
  await screen.getByRole("button", { name: m.userscripts_save() }).click();
  await expect.element(screen.getByRole("textbox", { name: m.userscripts_source() })).toBeVisible();
});

test("a script too large for one host message is refused at once and the editor stays open", async () => {
  native.scripts = [];
  native.problem = null;
  await page.viewport(640, 640);
  const screen = await render(UserScripts);
  await screen.getByRole("button", { name: m.userscripts_add() }).click();
  const editor = screen.getByRole("textbox", { name: m.userscripts_source() });
  const header =
    "// ==UserScript==\n// @name Big\n// @match https://example.com/*\n// ==/UserScript==\n";
  await editor.fill(header + "x".repeat(70 * 1024));
  await screen.getByRole("button", { name: m.userscripts_save() }).click();
  await expect.element(screen.getByText(m.userscripts_problem_too_large())).toBeVisible();
  expect(native.save).not.toHaveBeenCalled();
  await expect.element(editor).toBeVisible();
});
