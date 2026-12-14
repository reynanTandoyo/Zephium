import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { remembered } from "$domain/remembered";
import { taskSession } from "$domain/resources";
import { resourceTestServer } from "$shared/testing/resources/server";
import {
  TASK_SCOPE_KEY,
  pageView,
  rememberedTaskScope,
  setPageProfile,
  setPageView,
} from "../lib/page-view.svelte";
import PageHost from "./PageHost.svelte";

const native = vi.hoisted(() => ({
  call: vi.fn(),
  open: vi.fn(),
  profile: "00000000000000000000000945",
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ resourceCall: native.call, browserOpenUrl: native.open });
});
vi.mock("$domain/tabs", () => ({
  tabs: {
    profile: () => ({ id: native.profile }),
    activeTab: () => ({ url: "https://example.com", title: "Example" }),
  },
}));
vi.mock("$domain/surface", () => ({ surface: { open: vi.fn() } }));

afterEach(() => {
  remembered.remove(TASK_SCOPE_KEY);
});

test("Today empty state shows undated count and Show all tasks switches scope to All", async () => {
  native.profile = String(BigInt(native.profile) + 1n).padStart(26, "0");
  const server = resourceTestServer(native.profile);
  native.call.mockImplementation(server.call);
  setPageView({ scope: "today", trashed: false, board: false, list: null }, native.profile);
  const session = taskSession(native.profile, "page");
  await session.create({ title: "rfc-ed" });

  const screen = await render(PageHost);
  await expect.element(screen.getByText("1 task without a date")).toBeVisible();
  const showAll = screen.getByRole("button", { name: "Show all tasks" });
  await expect.element(showAll).toBeVisible();

  await showAll.click();
  await expect.element(screen.getByText("rfc-ed")).toBeVisible();
  expect(pageView().scope).toBe("all");
  expect(remembered.get(TASK_SCOPE_KEY)).toBe("all");
});

test("remembered task scope defaults to today and restores the last chosen scope", () => {
  remembered.remove(TASK_SCOPE_KEY);
  expect(rememberedTaskScope()).toBe("today");

  const first = String(BigInt(native.profile) + 10n).padStart(26, "0");
  setPageView({ scope: "upcoming", trashed: false, board: false, list: null }, first);
  expect(rememberedTaskScope()).toBe("upcoming");

  const second = String(BigInt(native.profile) + 11n).padStart(26, "0");
  setPageProfile(second);
  expect(pageView().scope).toBe("upcoming");
});
