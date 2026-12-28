import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import * as notices from "$session/notice.svelte";
import SidebarNotice from "../components/SidebarNotice.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

beforeEach(() => {
  const leftover = notices.notice();
  if (leftover) notices.dismiss(leftover.id);
});

test("a notice that offers Undo runs it once when pressed, and clears the notice", async () => {
  const screen = await render(SidebarNotice);
  const run = vi.fn();
  notices.show("x", "extension", { label: "Undo", run });

  const button = screen.getByRole("button", { name: "Undo" });
  await expect.element(button).toBeVisible();
  await button.click();

  expect(run).toHaveBeenCalledTimes(1);
  expect(notices.notice()).toBeNull();
  await expect.element(screen.getByRole("status")).not.toBeInTheDocument();
});

test("a notice without an undo renders no button", async () => {
  const screen = await render(SidebarNotice);
  notices.show("y");

  await expect.element(screen.getByRole("status")).toBeVisible();
  expect(screen.container.querySelector("button")).toBeNull();
});
