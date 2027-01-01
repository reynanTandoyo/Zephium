import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { McpServerSession } from "$domain/mcp-server";
import * as m from "$shared/i18n/messages";
import type { McpServerStateV1 } from "$shared/ipc/bindings";
import AiAccessSign from "../components/AiAccessSign.svelte";

const native = vi.hoisted(() => ({ stopAll: vi.fn() }));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ mcpServerStopAll: native.stopAll });
});

const state = (live: boolean, enabled = true, count = 1): McpServerStateV1 => ({
  enabled,
  running: enabled,
  live_sessions: live ? count : 0,
  pending_approvals: 0,
  apps: Array.from({ length: count }, (_, index) => ({
    id: `a${index + 1}`,
    kind: "claude_code" as const,
    label: index === 0 ? "Claude Code" : `App ${index + 1}`,
    mail: "read" as const,
    calendar: "off" as const,
    browse: "read" as const,
    past: "ask" as const,
    created_at: "0",
    last_used_at: null,
    live,
  })),
});

async function mount(initial: McpServerStateV1, compact?: boolean) {
  const session = new McpServerSession();
  session.state = initial;
  const onsettings = vi.fn();
  const screen = await render(AiAccessSign, { session, onsettings, compact });
  return { session, screen, onsettings };
}

const sign = () => document.querySelector<HTMLButtonElement>(".ai-sign");

test("shows nothing with no connected app or with the feature off", async () => {
  const { session } = await mount(state(false));
  expect(sign()).toBeNull();
  session.state = state(true, false);
  await Promise.resolve();
  expect(sign()).toBeNull();
});

test("shows the count and names of the connected apps", async () => {
  await mount(state(true));
  await expect.poll(() => sign()?.textContent?.trim()).toBe("1");
  expect(sign()?.title).toContain("Claude Code");
});

test("Stop all from the menu calls stopAll", async () => {
  native.stopAll.mockResolvedValue(state(false, false));
  await mount(state(true));
  sign()!.click();
  await page.getByRole("menuitem", { name: "Stop all AI apps" }).click();
  await expect.poll(() => native.stopAll).toHaveBeenCalledOnce();
  await expect.poll(sign).toBeNull();
});

test("the menu opens the AI access settings", async () => {
  const { onsettings } = await mount(state(true));
  sign()!.click();
  await page.getByRole("menuitem", { name: m.section_mcp_server() }).click();
  expect(onsettings).toHaveBeenCalledOnce();
});

test("nothing around it moves when the sign appears", async () => {
  const { session, screen } = await mount(state(false));
  const footer = document.createElement("footer");
  footer.textContent = "dock";
  screen.container.append(footer);
  const before = footer.getBoundingClientRect().toJSON();
  session.state = state(true);
  await expect.poll(sign).not.toBeNull();
  expect(footer.getBoundingClientRect().toJSON()).toEqual(before);
});

test("compact centres the sign in the narrow sidebar; default stays at the right edge", async () => {
  for (const count of [1, 12]) {
    const { screen } = await mount(state(true, true, count), true);
    screen.container.style.width = "56px";
    await expect.poll(sign).not.toBeNull();
    const button = sign()!;
    const parent = screen.container.getBoundingClientRect();
    const box = button.getBoundingClientRect();
    expect(button.parentElement!.getBoundingClientRect().height).toBe(0);
    expect(Math.abs(box.left + box.width / 2 - (parent.left + parent.width / 2))).toBeLessThanOrEqual(
      0.5,
    );
    screen.unmount();
  }

  const { screen } = await mount(state(true, true, 1));
  screen.container.style.width = "220px";
  await expect.poll(sign).not.toBeNull();
  const button = sign()!;
  const parent = screen.container.getBoundingClientRect();
  const box = button.getBoundingClientRect();
  expect(button.parentElement!.getBoundingClientRect().height).toBe(0);
  expect(parent.right - box.right).toBeLessThan(box.left - parent.left);
});
