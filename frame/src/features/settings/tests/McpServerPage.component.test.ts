import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type {
  McpServerActivityV1,
  McpServerAppV1,
  McpServerSnippetV1,
  McpServerStateV1,
} from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import * as m from "$shared/i18n/messages";
import McpServerPage from "../components/sections/McpServerPage.svelte";
import Stage from "./WorkContextStage.svelte";

const native = vi.hoisted(() => ({
  state: vi.fn(),
  setEnabled: vi.fn(),
  connect: vi.fn(),
  snippet: vi.fn(),
  setRights: vi.fn(),
  disconnect: vi.fn(),
  setUp: vi.fn(),
  activity: vi.fn(),
  clear: vi.fn(),
  stopAll: vi.fn(),
  undo: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mcpServerState: native.state,
    mcpServerSetEnabled: native.setEnabled,
    mcpServerConnect: native.connect,
    mcpServerSnippet: native.snippet,
    mcpServerSetRights: native.setRights,
    mcpServerDisconnect: native.disconnect,
    mcpServerSetUp: native.setUp,
    mcpServerActivity: native.activity,
    mcpServerClearActivity: native.clear,
    mcpServerStopAll: native.stopAll,
    mcpServerUndo: native.undo,
  });
});

const app = (over: Partial<McpServerAppV1> = {}): McpServerAppV1 => ({
  id: "app-1",
  kind: "claude_code",
  label: "My Claude",
  mail: "off",
  calendar: "read",
  browse: "change",
  past: "ask",
  created_at: "1766500000000",
  last_used_at: null,
  live: false,
  ...over,
});
const state = (enabled: boolean, apps: McpServerAppV1[] = []): McpServerStateV1 => ({
  enabled,
  running: enabled,
  apps,
  live_sessions: 0,
  pending_approvals: 0,
});
const COMMAND = 'claude mcp add zephium -- "C:\\Zephium\\zephium.exe" --mcp-bridge app-1';
const snippet: McpServerSnippetV1 = {
  app_id: "app-1",
  kind: "claude_code",
  command_line: COMMAND,
  config_json: '{\n  "mcpServers": { "zephium": { "command": "zephium.exe" } }\n}',
  config_place: ".mcp.json",
  can_set_up: true,
};
const row = (id: string, over: Partial<McpServerActivityV1> = {}): McpServerActivityV1 => ({
  id,
  at: "1766500000000",
  app_label: "My Claude",
  area: "mail",
  tool: "mail_search",
  risk: "read_private",
  result: "ok",
  can_undo: false,
  ...over,
});
const ok = <T>(data: T) => ({ status: "ok" as const, data });
const open = () =>
  render(Stage, { title: "AI access", description: "Description", page: McpServerPage });

/** The page slides in: measured before that ends, a box is off by a fraction,
 *  and a click makes the driver scroll. */
const settled = () => Promise.all(document.getAnimations().map((animation) => animation.finished));

beforeEach(async () => {
  await page.viewport(1100, 1000);
  for (const mock of Object.values(native)) mock.mockReset();
  native.state.mockResolvedValue(state(true, [app()]));
  native.activity.mockResolvedValue([]);
});
afterEach(async () => {
  vi.restoreAllMocks();
  await applyLanguage("en");
});

test("while it is off only the switch shows, and switching on asks Rust", async () => {
  native.state.mockResolvedValue(state(false));
  native.setEnabled.mockResolvedValue(state(true));
  const screen = await open();
  const toggle = screen.getByRole("switch", { name: "Let AI apps use Zephium" });
  await expect.element(toggle).toBeEnabled();
  await expect.element(toggle).not.toBeChecked();
  expect(screen.container.querySelectorAll(".mcp-page button:not(dialog button)")).toHaveLength(1);
  expect(native.activity).not.toHaveBeenCalled();

  await toggle.click();
  expect(native.setEnabled).toHaveBeenCalledWith(true);
  await expect.element(screen.getByRole("button", { name: "Stop all AI apps" })).toBeVisible();
});

test("connecting Claude Code shows its command in the same place and copies it", async () => {
  native.state.mockResolvedValue(state(true));
  native.connect.mockResolvedValue(ok(snippet));
  native.setUp.mockResolvedValue(ok(null));
  const write = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  const screen = await open();
  await expect.element(screen.getByRole("textbox", { name: "Name" })).toHaveValue("Claude Code");
  const content = screen.container.querySelector<HTMLElement>(".settings-content")!;
  const area = screen.container.querySelector<HTMLElement>("[data-setup-area]")!;
  await expect.element(screen.getByText("Nothing yet.")).toBeInTheDocument();
  await settled();
  const height = content.scrollHeight;
  const box = area.getBoundingClientRect().height;

  await screen.getByRole("button", { name: "Connect an app" }).last().click();
  expect(native.connect).toHaveBeenCalledWith({ kind: "claude_code", label: "Claude Code" });
  await expect.element(screen.getByText(COMMAND)).toBeVisible();
  await expect
    .element(screen.getByRole("heading", { name: "Add Zephium to Claude Code" }))
    .toHaveFocus();
  expect(area.getBoundingClientRect().height).toBe(box);
  expect(content.scrollHeight).toBe(height);

  const copy = screen.getByRole("button", { name: "Copy" }).first().element();
  const width = copy.getBoundingClientRect().width;
  await userEvent.click(copy);
  expect(write).toHaveBeenCalledWith(COMMAND);
  await expect
    .poll(() => screen.container.querySelector('[aria-live="polite"]')?.textContent)
    .toBe("Copied");
  expect(copy.getBoundingClientRect().width).toBe(width);

  await screen.getByRole("button", { name: "Set up for me" }).click();
  expect(native.setUp).toHaveBeenCalledWith("app-1", []);
  await screen.getByRole("button", { name: "Close" }).click();
  await expect.element(screen.getByText(COMMAND)).not.toBeInTheDocument();
  expect(content.scrollHeight).toBe(height);
});

test("the setup offers a switch per area that is not Off", async () => {
  native.snippet.mockResolvedValue(ok(snippet));
  native.setUp.mockResolvedValue(ok(null));
  const screen = await open();
  await screen.getByRole("button", { name: m.settings_mcp_server_show_setup() }).click();
  expect(native.snippet).toHaveBeenLastCalledWith("app-1", ["calendar", "browse"]);
  await expect.element(screen.getByRole("switch", { name: "Mail" })).toBeDisabled();
  await screen.getByRole("switch", { name: "Calendar" }).click();
  await expect.poll(() => native.snippet.mock.lastCall).toEqual(["app-1", ["browse"]]);
  // The last area stays on: none would mean every area.
  await expect
    .element(screen.getByRole("switch", { name: m.settings_mcp_server_area_browse() }))
    .toBeDisabled();
  await screen.getByRole("button", { name: "Set up for me" }).click();
  expect(native.setUp).toHaveBeenCalledWith("app-1", ["browse"]);
});

test("a right changes with the exact rights, by pointer and by arrow key", async () => {
  native.setRights
    .mockResolvedValueOnce(ok(state(true, [app({ mail: "read" })])))
    .mockResolvedValueOnce(ok(state(true, [app({ mail: "change" })])));
  const screen = await open();
  const mail = screen.getByRole("radiogroup", { name: "My Claude: Mail" });
  await mail.getByRole("radio", { name: "Read", exact: true }).click();
  expect(native.setRights).toHaveBeenLastCalledWith({
    app_id: "app-1",
    mail: "read",
    calendar: "read",
    browse: "change",
    past: "ask",
  });
  await expect.element(mail.getByRole("radio", { name: "Read", exact: true })).toBeChecked();
  await userEvent.keyboard("{ArrowRight}");
  expect(native.setRights).toHaveBeenLastCalledWith({
    app_id: "app-1",
    mail: "change",
    calendar: "read",
    browse: "change",
    past: "ask",
  });
  const change = mail.getByRole("radio", { name: "Read and change" });
  await expect.element(change).toBeChecked();
  await expect.element(change).toHaveFocus();
});

test("the history row shows its choice, and a change sends it alone", async () => {
  native.state.mockResolvedValue(state(true, [app({ past: "allowed" })]));
  native.setRights.mockResolvedValueOnce(ok(state(true, [app({ past: "ask" })])));
  const screen = await open();
  const past = screen.getByRole("radiogroup", { name: "My Claude: History and downloads" });
  await expect.element(past.getByRole("radio", { name: "Allowed" })).toBeChecked();
  await past.getByRole("radio", { name: "Ask me" }).click();
  expect(native.setRights).toHaveBeenLastCalledWith({
    app_id: "app-1",
    mail: "off",
    calendar: "read",
    browse: "change",
    past: "ask",
  });
  await expect.element(past.getByRole("radio", { name: "Ask me" })).toBeChecked();
});

test("the history row stays in place and is disabled while Tabs and pages is Off", async () => {
  const screen = await open();
  const past = screen.getByRole("radiogroup", { name: "My Claude: History and downloads" });
  await expect.element(past.getByRole("radio", { name: "Ask me" })).toBeEnabled();
  await settled();
  const before = past.element().getBoundingClientRect();
  emitNativeEvent("mcpServerChanged", state(true, [app({ browse: "off" })]));
  for (const option of ["Off", "Ask me", "Allowed"]) {
    await expect.element(past.getByRole("radio", { name: option, exact: true })).toBeDisabled();
  }
  await expect.element(past.getByRole("radio", { name: "Ask me" })).toBeChecked();
  const after = past.element().getBoundingClientRect();
  expect([after.top, after.height, after.left, after.width]).toEqual([
    before.top,
    before.height,
    before.left,
    before.width,
  ]);
});

test("a refused right stays where it was and says so without moving the page", async () => {
  native.setRights.mockResolvedValue({ status: "error", error: "unavailable" });
  const screen = await open();
  const mail = screen.getByRole("radiogroup", { name: "My Claude: Mail" });
  await expect.element(mail).toBeVisible();
  await settled();
  const before = mail.element().getBoundingClientRect().top;
  await mail.getByRole("radio", { name: "Read", exact: true }).click();
  await expect
    .element(screen.getByRole("alert"))
    .toHaveTextContent("That did not work. Try again.");
  await expect.element(mail.getByRole("radio", { name: "Off" })).toBeChecked();
  expect(mail.element().getBoundingClientRect().top).toBe(before);
});

test("Disconnect asks first", async () => {
  native.disconnect.mockResolvedValue(ok(state(true)));
  const screen = await open();
  const row = screen.getByRole("group", { name: "My Claude" });
  await row.getByRole("button", { name: "Disconnect" }).click();
  const dialog = screen.getByRole("dialog");
  await expect.element(dialog).toHaveTextContent("Disconnect My Claude?");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(native.disconnect).not.toHaveBeenCalled();

  await row.getByRole("button", { name: "Disconnect" }).click();
  await dialog.getByRole("button", { name: "Disconnect" }).click();
  expect(native.disconnect).toHaveBeenCalledWith("app-1");
  await expect.element(row).not.toBeInTheDocument();
});

test("Stop all ends everything and leaves only the switch", async () => {
  native.stopAll.mockResolvedValue(state(false));
  const screen = await open();
  const stop = screen.getByRole("button", { name: "Stop all AI apps" });
  await stop.click();
  expect(native.stopAll).toHaveBeenCalledTimes(1);
  await expect.element(stop).not.toBeInTheDocument();
});

test("activity names each tool and result, and Show more asks for 200 rows", async () => {
  native.activity.mockResolvedValue([
    row("1"),
    row("2", { tool: "made_up_tool", result: "refused:busy" }),
    row("3", { area: "server", tool: "connect", result: "timeout" }),
    ...Array.from({ length: 47 }, (_, at) => row(`${at + 4}`, { tool: "mail_read" })),
  ]);
  native.clear.mockResolvedValue(true);
  const screen = await open();
  const rows = screen.getByRole("listitem");
  await expect.element(rows.nth(0)).toHaveTextContent(/Searched mail.*My Claude.*Mail.*Done/u);
  await expect.element(rows.nth(1)).toHaveTextContent(/Other.*Refused/u);
  await expect.element(rows.nth(2)).toHaveTextContent(/Started a session.*No answer/u);
  expect(native.activity).toHaveBeenLastCalledWith(50);
  await screen.getByRole("button", { name: "Show more" }).click();
  await expect.poll(() => native.activity.mock.lastCall).toEqual([200]);
  await screen.getByRole("button", { name: "Clear activity" }).click();
  expect(native.clear).toHaveBeenCalledTimes(1);
  await expect.element(screen.getByText("Nothing yet.")).toBeVisible();
});

test("only a row that can be undone offers Undo, and every row keeps one height", async () => {
  native.activity.mockResolvedValue([row("1", { can_undo: true }), row("2")]);
  native.undo.mockResolvedValue(true);
  const screen = await open();
  const rows = screen.getByRole("listitem");
  const undo = rows.nth(0).getByRole("button", { name: "Undo" });
  await expect.element(undo).toBeVisible();
  await expect.element(rows.nth(1).getByRole("button")).not.toBeInTheDocument();
  await settled();
  expect(rows.nth(1).element().clientHeight).toBe(rows.nth(0).element().clientHeight);
  await undo.click();
  expect(native.undo).toHaveBeenCalledWith("1");
  await expect.poll(() => native.activity.mock.calls.length).toBeGreaterThan(1);
});

test("an announced change shows at once", async () => {
  const screen = await open();
  await expect.element(screen.getByText("0 connected now")).toBeVisible();
  emitNativeEvent("mcpServerChanged", { ...state(true, [app({ live: true })]), live_sessions: 1 });
  await expect.element(screen.getByText("1 connected now")).toBeVisible();
});

test("German fits, also in a narrow window", async () => {
  await applyLanguage("de");
  native.snippet.mockResolvedValue(ok(snippet));
  for (const width of [1100, 640]) {
    await page.viewport(width, 1000);
    const screen = await open();
    await screen.getByRole("button", { name: m.settings_mcp_server_show_setup() }).click();
    await expect.element(screen.getByText(COMMAND)).toBeVisible();
    const root = screen.container.querySelector<HTMLElement>(".mcp-page")!;
    const edge = root.getBoundingClientRect();
    expect(root.scrollWidth, `${width}`).toBeLessThanOrEqual(root.clientWidth);
    for (const element of root.querySelectorAll<HTMLElement>("button, .segmented, pre, p")) {
      const box = element.getBoundingClientRect();
      if (!box.width) continue;
      expect(box.right, `${width} ${element.textContent}`).toBeLessThanOrEqual(edge.right + 1);
      expect(box.left, `${width} ${element.textContent}`).toBeGreaterThanOrEqual(edge.left - 1);
    }
    await screen.unmount();
  }
});
