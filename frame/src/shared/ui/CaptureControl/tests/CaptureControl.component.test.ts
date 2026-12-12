import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import CaptureControl from "../CaptureControl.svelte";

test("a live camera reads as recording and opens its menu under itself", async () => {
  const onOpen = vi.fn();
  const screen = await render(CaptureControl, {
    onOpen,
    site: "https://call.example/room/42?token=secret#join",
    capture: { camera: "active", microphone: "active" },
  });
  const control = screen.getByRole("button", { name: "Camera and microphone for call.example" });
  await expect.element(control).toHaveAttribute("title", "Camera in use, Microphone in use");
  await expect.element(control).toHaveAttribute("aria-haspopup", "menu");
  await expect.element(control).toHaveAttribute("data-live");
  await control.click();
  expect(onOpen).toHaveBeenCalledOnce();
  const [x, y] = onOpen.mock.calls[0] as [number, number];
  const rect = control.element().getBoundingClientRect();
  expect(x).toBe(rect.left);
  expect(y).toBe(rect.bottom);
});

test("muted capture is labelled truthfully and is not drawn as recording", async () => {
  const screen = await render(CaptureControl, {
    onOpen: vi.fn(),
    site: "https://call.example/",
    capture: { camera: "none", microphone: "muted" },
  });
  const control = screen.getByRole("button", { name: "Microphone for call.example" });
  await expect.element(control).toHaveAttribute("title", "Microphone muted");
  await expect.element(control).not.toHaveAttribute("data-live");
});

// Fork (T-795): the name says the site's host and only the devices in use;
// the page's path, query and fragment never reach assistive technology.
test("the indicator is named by the host and by what is in use, never the whole address", async () => {
  const screen = await render(CaptureControl, {
    onOpen: vi.fn(),
    site: "https://user:pass@meet.example:8443/call/7?code=abc#x",
    capture: { camera: "active", microphone: "none" },
  });
  const control = screen.getByRole("button", { name: "Camera for meet.example" });
  await expect.element(control).toBeVisible();
  const name = control.element().getAttribute("aria-label") ?? "";
  for (const part of ["https:", "/call", "code=", "#x", "user", "8443"]) {
    expect(name).not.toContain(part);
  }
  await screen.rerender({
    onOpen: vi.fn(),
    site: "Untitled call",
    capture: { camera: "muted", microphone: "active" },
  });
  // A tab with no address is named by the title it was given.
  await expect
    .element(screen.getByRole("button", { name: "Camera and microphone for Untitled call" }))
    .toBeVisible();
});
