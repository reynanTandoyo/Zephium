import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";

import PageQrCard from "../components/PageQrCard.svelte";

const URL_TEXT = "https://example.com/hello";

function stubClipboard() {
  const writeText = vi.fn(async () => {});
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  return writeText;
}

test("renders the QR svg, the host and Copy link for a URL", async () => {
  const screen = await render(PageQrCard, { url: URL_TEXT, onclose: vi.fn() });

  const svg = screen.container.querySelector("svg.qr-svg");
  expect(svg).not.toBeNull();
  expect(svg?.querySelector("path")?.getAttribute("d")).toContain("M0,0h1v1h-1z");
  await expect.element(screen.getByText("example.com")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: /Copy link/iu })).toBeVisible();
});

test("Copy link writes the URL to the clipboard", async () => {
  const writeText = stubClipboard();
  const screen = await render(PageQrCard, { url: URL_TEXT, onclose: vi.fn() });

  await screen.getByRole("button", { name: /Copy link/iu }).click();

  expect(writeText).toHaveBeenCalledWith(URL_TEXT);
  await expect.element(screen.getByRole("button", { name: /Copied/iu })).toBeVisible();
});

test("the card keeps its size when Copy link changes its label", async () => {
  stubClipboard();
  const screen = await render(PageQrCard, { url: URL_TEXT, onclose: vi.fn() });

  const card = screen.container.querySelector<HTMLElement>(".qr-card")!;
  const svg = screen.container.querySelector<HTMLElement>(".qr-svg")!;
  const button = screen.getByRole("button", { name: /Copy link/iu }).element() as HTMLElement;
  // Measure once the fonts have loaded: a late web font changes text widths on
  // its own and would look like the label swap moving things.
  await document.fonts.ready;
  await new Promise((resolve) => requestAnimationFrame(resolve));
  const before = {
    card: card.getBoundingClientRect(),
    svg: svg.getBoundingClientRect(),
    button: button.getBoundingClientRect(),
  };

  await screen.getByRole("button", { name: /Copy link/iu }).click();
  await expect.element(screen.getByRole("button", { name: /Copied/iu })).toBeVisible();

  const after = {
    card: card.getBoundingClientRect(),
    svg: svg.getBoundingClientRect(),
    button: button.getBoundingClientRect(),
  };
  for (const key of ["card", "svg", "button"] as const) {
    expect(after[key].width, key).toBe(before[key].width);
    expect(after[key].height, key).toBe(before[key].height);
    expect(after[key].left, key).toBe(before[key].left);
    expect(after[key].top, key).toBe(before[key].top);
  }
});

test("the close button calls onclose", async () => {
  const onclose = vi.fn();
  const screen = await render(PageQrCard, { url: URL_TEXT, onclose });

  await screen.getByRole("button", { name: /close/iu }).click();

  expect(onclose).toHaveBeenCalledTimes(1);
});
