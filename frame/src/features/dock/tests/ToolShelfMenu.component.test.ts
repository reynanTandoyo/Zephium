import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import ToolShelf from "../components/ToolShelf.svelte";

const native = vi.hoisted(() => ({ runCommand: vi.fn(), toolsMenuPopup: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: native.runCommand,
    toolsMenuPopup: native.toolsMenuPopup,
  });
});

vi.mock("$domain/preferences", async (original) => {
  const mod = await original<typeof import("$domain/preferences")>();
  return {
    ...mod,
    preferences: {
      ...mod.preferences,
      enabled: (kind: string) => kind !== "time",
    },
  };
});

beforeEach(() => {
  vi.clearAllMocks();
  native.runCommand.mockResolvedValue({ accepted: true, operation_id: "cmd" });
  native.toolsMenuPopup.mockResolvedValue(true);
});

test("right-clicking the tool shelf opens the shared DOM menu and runs Notes", async () => {
  const screen = await render(ToolShelf);

  const shelf = screen.container.querySelector(".shelf")!;
  shelf.dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 80, clientY: 160 }),
  );

  const menu = screen.getByRole("menu", { name: "Tools" });
  await expect.element(menu).toBeVisible();
  expect(native.toolsMenuPopup).not.toHaveBeenCalled();

  await expect
    .element(screen.getByRole("menuitem", { name: "Time", exact: true }))
    .not.toBeInTheDocument();

  const notesAction = screen.getByRole("menuitem", { name: "Notes", exact: true });
  await userEvent.click(notesAction);

  expect(native.runCommand).toHaveBeenCalledExactlyOnceWith("tool.notes");
  await expect.element(menu).not.toBeInTheDocument();
});
