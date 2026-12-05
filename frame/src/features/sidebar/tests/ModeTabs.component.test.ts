import { afterEach, expect, onTestFinished, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { mailUnread } from "$domain/mail";
import { surface } from "$domain/surface";
import { preferences } from "$domain/preferences";
import { emitNativeEvent } from "$shared/testing/native-events";
import ModeTabs from "../components/ModeTabs.svelte";

const native = vi.hoisted(() => ({
  run: vi.fn(async () => ({ accepted: true, operation_id: null })),
  settings: {} as Record<string, string>,
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: native.run,
    settingGet: async (key: string) => native.settings[key] ?? null,
  });
});

afterEach(() => {
  surface.dispose();
  preferences.dispose();
  native.settings = {};
});

test("the lit half follows native confirmation rather than command admission", async () => {
  await surface.init();
  const screen = await render(ModeTabs);
  const browse = screen.getByRole("radio", { name: "Browse", exact: true });
  const work = screen.getByRole("radio", { name: "Work", exact: true });

  await expect.element(browse).toHaveAttribute("aria-checked", "true");

  await work.click();
  expect(native.run).toHaveBeenCalledWith("browser.work");
  // Admission is not arrival: the thumb stays on Browse until native says so.
  await expect.element(work).toHaveAttribute("aria-checked", "false");
  emitNativeEvent("uiCommand", "browser.work");
  await expect.element(work).toHaveAttribute("aria-checked", "true");
  await expect.element(browse).toHaveAttribute("aria-checked", "false");

  await browse.click();
  expect(native.run).toHaveBeenCalledWith("browser.return");
  emitNativeEvent("uiCommand", "browser.return");
  await expect.element(browse).toHaveAttribute("aria-checked", "true");
});

test("re-selecting the side already showing asks native for nothing", async () => {
  await surface.init();
  const screen = await render(ModeTabs);
  native.run.mockClear();

  await screen.getByRole("radio", { name: "Browse", exact: true }).click();
  expect(native.run).not.toHaveBeenCalled();
});

test("the rail's switch marks where you are and goes to the other in one click", async () => {
  await surface.init();
  const screen = await render(ModeTabs, { compact: true });
  const browse = screen.getByRole("button", { name: "Browse", exact: true });
  const work = screen.getByRole("button", { name: "Work", exact: true });
  await expect.element(browse).toHaveAttribute("aria-pressed", "true");
  await work.click();
  expect(native.run).toHaveBeenCalledWith("browser.work");
  // The thumb moves only once native has moved there.
  await expect.element(work).toHaveAttribute("aria-pressed", "false");
  emitNativeEvent("uiCommand", "browser.work");
  await expect.element(work).toHaveAttribute("aria-pressed", "true");
});

test("with every other mode off the column has no switch at either width, and it comes back on", async () => {
  native.settings["work.enabled"] = "false";
  native.settings["mail.enabled"] = "false";
  native.settings["calendar.enabled"] = "false";
  await preferences.init();
  await surface.init();
  const wide = await render(ModeTabs);
  const rail = await render(ModeTabs, { compact: true, standalone: true });
  await expect.element(wide.getByRole("radio", { name: "Work" })).not.toBeInTheDocument();
  await expect.element(rail.getByRole("button", { name: "Work" })).not.toBeInTheDocument();
  expect(wide.container.textContent?.trim()).toBe("");

  emitNativeEvent("uiCommand", "preference.work.enabled=true");
  await expect.element(wide.getByRole("radio", { name: "Work", exact: true })).toBeVisible();
  await expect.element(rail.getByRole("button", { name: "Work", exact: true })).toBeVisible();
});

test("Mail and Calendar sit beside Browse and Work and each asks for its own page", async () => {
  await surface.init();
  const screen = await render(ModeTabs);
  const names = ["Browse", "Work", "Mail", "Calendar"];
  for (const name of names)
    await expect.element(screen.getByRole("radio", { name, exact: true })).toBeVisible();
  for (const [name, command] of [
    ["Mail", "browser.mail"],
    ["Calendar", "browser.calendar"],
  ] as const) {
    await screen.getByRole("radio", { name, exact: true }).click();
    expect(native.run).toHaveBeenLastCalledWith(command);
    emitNativeEvent("uiCommand", command);
    await expect
      .element(screen.getByRole("radio", { name, exact: true }))
      .toHaveAttribute("aria-checked", "true");
  }
});

test("the rail's switch has one cell per enabled mode and its thumb follows the mode", async () => {
  await surface.init();
  const screen = await render(ModeTabs, { compact: true });
  const group = screen.getByRole("group").element() as HTMLElement;
  expect(group.style.getPropertyValue("--count")).toBe("4");
  emitNativeEvent("uiCommand", "browser.calendar");
  await expect.poll(() => group.style.getPropertyValue("--index")).toBe("3");
});

test("a mode whose feature is off leaves the switch, and the switch ends below two modes", async () => {
  native.settings["mail.enabled"] = "false";
  await preferences.init();
  await surface.init();
  const screen = await render(ModeTabs);
  await expect.element(screen.getByRole("radio", { name: "Mail" })).not.toBeInTheDocument();
  await expect.element(screen.getByRole("radio", { name: "Calendar" })).toBeVisible();
  emitNativeEvent("uiCommand", "preference.work.enabled=false");
  emitNativeEvent("uiCommand", "preference.calendar.enabled=false");
  await expect.element(screen.getByRole("radio", { name: "Browse" })).not.toBeInTheDocument();
});

test("the four segments carry icons only, each named and titled for its mode, equal in width", async () => {
  await surface.init();
  const screen = await render(ModeTabs);
  const widths = new Set<number>();
  for (const name of ["Browse", "Work", "Mail", "Calendar"]) {
    const segment = screen.getByRole("radio", { name, exact: true });
    await expect.element(segment).toHaveAttribute("title", name);
    const element = segment.element() as HTMLElement;
    expect(element.querySelector("svg")?.getBoundingClientRect().width).toBe(18);
    const text = element.querySelector(".text") as HTMLElement;
    expect(text.getBoundingClientRect().width).toBeLessThanOrEqual(1);
    widths.add(Math.round(element.getBoundingClientRect().width));
  }
  expect(widths.size).toBe(1);
});

test("the arrow keys move between the four segments and ask native for each", async () => {
  await surface.init();
  const screen = await render(ModeTabs);
  (screen.getByRole("radio", { name: "Browse", exact: true }).element() as HTMLElement).focus();
  for (const [name, command] of [
    ["Work", "browser.work"],
    ["Mail", "browser.mail"],
    ["Calendar", "browser.calendar"],
  ] as const) {
    await userEvent.keyboard("{ArrowRight}");
    expect(native.run).toHaveBeenLastCalledWith(command);
    emitNativeEvent("uiCommand", command);
    await expect
      .element(screen.getByRole("radio", { name, exact: true }))
      .toHaveAttribute("aria-checked", "true");
  }
});

test("Mail's unread count rides on its segment and is read out", async () => {
  await surface.init();
  const screen = await render(ModeTabs);
  await expect.poll(() => mailUnread.total >= 0).toBe(true);
  mailUnread.total = 3;
  await expect.element(screen.getByText("Mail, 3 unread")).toBeInTheDocument();
  const badge = screen.container.querySelector(".badge") as HTMLElement;
  const mail = (
    screen.getByRole("radio", { name: "Mail", exact: true }).element() as HTMLElement
  ).getBoundingClientRect();
  const at = badge.getBoundingClientRect();
  expect(Math.abs(at.left + at.width * 0.7 - mail.right)).toBeLessThan(2);
});

test("the rail stacks the four modes in one column no wider than a cell", async () => {
  // A cell is a rail tab's tile (`--row-sidebar`); this file loads no tokens, so
  // the tile is set here. ModeRailSize.component.test.ts checks it with the real ones.
  const TILE = 36;
  document.documentElement.style.setProperty("--row-sidebar", `${TILE}px`);
  onTestFinished(() => {
    document.documentElement.style.removeProperty("--row-sidebar");
  });
  await surface.init();
  const screen = await render(ModeTabs, { compact: true });
  const group = screen.getByRole("group").element() as HTMLElement;
  const cells: DOMRect[] = [];
  for (const name of ["Browse", "Work", "Mail", "Calendar"]) {
    const cell = screen.getByRole("button", { name, exact: true });
    await expect.element(cell).toBeVisible();
    // Named by its label; the shared tooltip replaced the native title (T-516).
    expect((cell.element() as HTMLElement).hasAttribute("title")).toBe(false);
    cells.push((cell.element() as HTMLElement).getBoundingClientRect());
  }
  const bounds = group.getBoundingClientRect();
  for (const [at, cell] of cells.entries()) {
    expect(cell.left).toBe(cells[0]?.left);
    expect(cell.width).toBe(TILE);
    if (at > 0) expect(cell.top).toBeGreaterThan(cells[at - 1]?.top ?? 0);
  }
  // The switch is one cell wide plus its padding, however many modes it holds.
  expect(bounds.width).toBeLessThanOrEqual(TILE + 4);
  emitNativeEvent("uiCommand", "browser.calendar");
  const thumb = group.querySelector(".thumb") as HTMLElement;
  await expect
    .poll(() => Math.round(thumb.getBoundingClientRect().top - bounds.top))
    .toBeGreaterThan(60);
});

test("in the rail the arrow keys walk down and up the modes", async () => {
  await surface.init();
  const screen = await render(ModeTabs, { compact: true });
  (screen.getByRole("button", { name: "Browse", exact: true }).element() as HTMLElement).focus();
  await userEvent.keyboard("{ArrowDown}");
  expect(native.run).toHaveBeenLastCalledWith("browser.work");
  emitNativeEvent("uiCommand", "browser.work");
  await userEvent.keyboard("{ArrowDown}");
  expect(native.run).toHaveBeenLastCalledWith("browser.mail");
  emitNativeEvent("uiCommand", "browser.mail");
  await userEvent.keyboard("{ArrowUp}");
  expect(native.run).toHaveBeenLastCalledWith("browser.work");
});

test("the rail's Mail cell carries the unread count", async () => {
  await surface.init();
  const screen = await render(ModeTabs, { compact: true });
  await expect.poll(() => mailUnread.total >= 0).toBe(true);
  mailUnread.total = 5;
  await expect.element(screen.getByRole("button", { name: "Mail, 5 unread" })).toBeVisible();
  await expect.element(screen.getByText("5", { exact: true })).toBeVisible();
});
