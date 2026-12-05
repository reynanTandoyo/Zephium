import { afterEach, expect, test, vi } from "vitest";

const host = vi.hoisted(() => ({ accept: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ pageAssistMailNoticeAccept: host.accept });
});

const { mailNotice } = await import("../index");

afterEach(() => {
  host.accept.mockReset();
  mailNotice.reset();
});

test("the notice is needed only after Rust refused a Mail ask for that app", () => {
  expect(mailNotice.needed("claude_code")).toBe(false);
  mailNotice.refused("claude_code");
  expect(mailNotice.needed("claude_code")).toBe(true);
});

test("accept sends the app name to Rust and clears the need when Rust recorded it", async () => {
  host.accept.mockResolvedValue(true);
  mailNotice.refused("claude_code");
  expect(await mailNotice.accept("claude_code")).toBe(true);
  expect(host.accept).toHaveBeenCalledWith({ app: "claude_code" });
  expect(mailNotice.needed("claude_code")).toBe(false);
});

test("a refused or failed accept keeps the notice needed", async () => {
  mailNotice.refused("claude_code");
  host.accept.mockResolvedValue(false);
  expect(await mailNotice.accept("claude_code")).toBe(false);
  expect(mailNotice.needed("claude_code")).toBe(true);
  host.accept.mockRejectedValue(new Error("ipc down"));
  expect(await mailNotice.accept("claude_code")).toBe(false);
  expect(mailNotice.needed("claude_code")).toBe(true);
});

test("an empty, over-long or control-character name is ignored and never sent", async () => {
  for (const bad of ["", "a".repeat(65), "claude\ncode"]) {
    mailNotice.refused(bad);
    expect(mailNotice.needed(bad), JSON.stringify(bad)).toBe(false);
    expect(await mailNotice.accept(bad)).toBe(false);
  }
  expect(host.accept).not.toHaveBeenCalled();
});

test("each AI app has its own notice", async () => {
  host.accept.mockResolvedValue(true);
  mailNotice.refused("claude_code");
  mailNotice.refused("antigravity");
  await mailNotice.accept("claude_code");
  expect(mailNotice.needed("claude_code")).toBe(false);
  expect(mailNotice.needed("antigravity")).toBe(true);
});
