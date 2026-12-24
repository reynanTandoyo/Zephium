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
