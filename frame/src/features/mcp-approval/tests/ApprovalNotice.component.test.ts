import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import * as attention from "$session/attention.svelte";
import type { McpServerApprovalV1 } from "$shared/ipc/bindings";
import ApprovalNotice from "../components/ApprovalNotice.svelte";

const approval: McpServerApprovalV1 = {
  id: "a",
  app_label: "Claude Code",
  area: "mail",
  risk: "outward",
  label: "Send <b>mail</b>",
  rows: [],
  body: null,
  expires_in_ms: 120_000,
};

test("names the app and the action as text, and Review asks for the card", async () => {
  const onreview = vi.fn();
  const screen = await render(ApprovalNotice, { approval, onreview });
  await expect
    .element(screen.getByRole("status"))
    .toHaveTextContent("Claude Code asks: Send <b>mail</b>");
  await screen.getByRole("button", { name: "Review" }).click();
  expect(onreview).toHaveBeenCalledOnce();
});

test("stays one line with a long label", async () => {
  const screen = await render(ApprovalNotice, { approval, onreview: () => {} });
  const status = screen.getByRole("status");
  const height = status.element().getBoundingClientRect().height;
  await screen.rerender({ approval: { ...approval, label: "Delete ".repeat(60) } });
  await expect.element(status).toHaveTextContent("Delete Delete");
  expect(status.element().getBoundingClientRect().height).toBe(height);
});

test("holds a hidden column out only while it is shown", async () => {
  const screen = await render(ApprovalNotice, { approval, onreview: () => {} });
  expect(attention.wanted()).toBe(true);
  await screen.unmount();
  expect(attention.wanted()).toBe(false);
});
