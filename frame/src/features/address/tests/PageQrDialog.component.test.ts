import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";

const modal = vi.hoisted(() => {
  const release = vi.fn();
  return { release, hold: vi.fn(() => release) };
});
vi.mock("$domain/surface", () => ({ holdChromeModal: modal.hold }));

import PageQrDialog from "../components/PageQrDialog.svelte";
import { qrRequest } from "../lib/qr-request.svelte";

afterEach(() => {
  qrRequest.close();
});

test("renders SVG QR code and host for an https page and ignores internal pages", async () => {
  const screen = await render(PageQrDialog);

  expect(qrRequest.open("zephium://settings")).toBe(false);
  expect(qrRequest.current()).toBeNull();
  expect(screen.container.querySelector("svg.qr-svg")).toBeNull();

  expect(qrRequest.open("https://example.com/hello")).toBe(true);
  await expect.element(screen.getByText("example.com")).toBeVisible();
  const svg = screen.container.querySelector("svg.qr-svg");
  expect(svg).not.toBeNull();
  expect(svg?.querySelector("path")?.getAttribute("d")).toContain("M0,0h1v1h-1z");
  await expect.element(screen.getByRole("button", { name: /Copy link/iu })).toBeVisible();
});

test("the page leaves the screen while the QR popover is open", async () => {
  await render(PageQrDialog);

  modal.hold.mockClear();
  modal.release.mockClear();
  expect(qrRequest.open("https://example.com/hello")).toBe(true);
  await expect.poll(() => modal.hold.mock.calls.length).toBe(1);
  expect(modal.release).not.toHaveBeenCalled();

  qrRequest.close();
  await expect.poll(() => modal.release.mock.calls.length).toBe(1);
});

test("the close button sits inside the card, also with a long title", async () => {
  const screen = await render(PageQrDialog);

  expect(qrRequest.open("https://example.com/hello")).toBe(true);
  await expect.element(screen.getByText("example.com")).toBeVisible();

  const dialog = screen.container.querySelector("dialog.qr-dialog");
  expect(dialog).not.toBeNull();
  const closeButton = screen.getByRole("button", { name: /close/iu });
  await expect.element(closeButton).toBeVisible();

  const assertInside = () => {
    const dialogRect = dialog!.getBoundingClientRect();
    const closeRect = closeButton.element().getBoundingClientRect();
    expect(closeRect.right).toBeLessThanOrEqual(dialogRect.right - 8);
    expect(closeRect.left).toBeGreaterThanOrEqual(dialogRect.left);
    expect(closeRect.top).toBeGreaterThanOrEqual(dialogRect.top);
  };

  assertInside();

  dialog!.querySelector("h2")!.textContent = "A".repeat(120);
  assertInside();
});
