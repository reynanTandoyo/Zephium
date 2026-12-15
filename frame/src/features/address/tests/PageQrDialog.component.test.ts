import { afterEach, expect, test } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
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
