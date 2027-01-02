import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import type { McpServerApprovalV1 } from "$shared/ipc/bindings";
import ApprovalWaiting from "../components/ApprovalWaiting.svelte";

const approval: McpServerApprovalV1 = {
  id: "a",
  app_label: "Claude Code",
  area: "mail",
  risk: "outward",
  label: "Send this email",
  rows: [],
  body: null,
  expires_in_ms: 120_000,
};

afterEach(cleanup);

test("it says who asks, how many wait, and opens the card", async () => {
  const onreview = vi.fn();
  const screen = await render(ApprovalWaiting, { approval, count: 2, onreview });
  const sign = screen.getByRole("button", { name: "Claude Code asks: Send this email" });
  await expect.element(sign).toHaveTextContent("2");
  // The slot takes no height, so nothing around it moves.
  expect(sign.element().parentElement!.getBoundingClientRect().height).toBe(0);
  // It hangs above its slot, which stands at the top of this page.
  (sign.element() as HTMLButtonElement).click();
  expect(onreview).toHaveBeenCalledOnce();
});

test("compact centres the sign in the narrow sidebar; default stays at the right edge", async () => {
  for (const count of [2, 12]) {
    const screen = await render(ApprovalWaiting, {
      approval,
      count,
      compact: true,
      onreview: vi.fn(),
    });
    screen.container.style.width = "56px";
    const button = screen.getByRole("button").element();
    const parent = screen.container.getBoundingClientRect();
    const box = button.getBoundingClientRect();
    expect(button.parentElement!.getBoundingClientRect().height).toBe(0);
    expect(
      Math.abs(box.left + box.width / 2 - (parent.left + parent.width / 2)),
    ).toBeLessThanOrEqual(0.5);
    screen.unmount();
  }

  const screen = await render(ApprovalWaiting, { approval, count: 2, onreview: vi.fn() });
  screen.container.style.width = "220px";
  const button = screen.getByRole("button").element();
  const parent = screen.container.getBoundingClientRect();
  const box = button.getBoundingClientRect();
  expect(button.parentElement!.getBoundingClientRect().height).toBe(0);
  expect(parent.right - box.right).toBeLessThan(box.left - parent.left);
});
