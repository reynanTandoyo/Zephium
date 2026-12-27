import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import "$styles/global.css";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { emitNativeEvent } from "$shared/testing/native-events";
import type { SidebarNodeView, TabView } from "$shared/ipc/bindings";
import { essentials, tabs } from "$domain/tabs";
import EssentialsList from "../components/EssentialsList.svelte";

const native = vi.hoisted(() => ({ accept: true }));
const add = vi.hoisted(() =>
  vi.fn(async (_url: string) => ({ accepted: native.accept, operation_id: null })),
);
const run = vi.hoisted(() =>
  vi.fn(async (_id: string, _action: string, _capture: string | null) => ({
    accepted: true,
    operation_id: null,
  })),
);

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ tabsBootstrap: async () => {}, essentialAdd: add, tabMenuRun: run });
});

const YOUTUBE = "https://www.youtube.com/";
const GITHUB = "https://github.com/";
const PAGE = "https://www.youtube.com/watch?v=1";
const REFUSED = "Enter a web address that starts with http:// or https://.";
let clock = Date.now();

type Id = "yt" | "gh";

// "yt" has its own name; "gh" has none, so its row shows the page's title.
const TABS: Record<Id, TabView> = {
  yt: tabFixture({
    id: "yt",
    title: "A video",
    url: PAGE,
    essential: { start_url: YOUTUBE, name: "Videos" },
  }),
  gh: tabFixture({
    id: "gh",
    title: "GitHub",
    url: GITHUB,
    essential: { start_url: GITHUB, name: null },
  }),
};

function project(
  kept: Id[] = ["yt", "gh"],
  profile: { id: string; name: string; kind: "incognito" } | null = null,
) {
  const stamp = revision((clock += 1));
  emitNativeEvent("itemsChanged", {
    projection_revision: stamp,
    profile,
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes: kept.map((id) => ({
      id,
      parent_id: null,
      section: "favorites",
      kind: { type: "tab", tab_id: id },
    })) as SidebarNodeView[],
    tabs: kept.map((id) => ({ ...TABS[id], projection_revision: stamp })),
    active: null,
    split_group: null,
  });
}

beforeEach(async () => {
  await tabs.init();
});

afterEach(async () => {
  await cleanup();
  essentials.closeEdit();
  tabs.dispose();
  native.accept = true;
  add.mockClear();
  run.mockClear();
});

test("each Essential shows its icon, name, start page and the Edit and Remove buttons", async () => {
  project();
  const screen = await render(EssentialsList);

  expect(screen.container.querySelector('[data-setting="tabs.essentials"]')).not.toBeNull();
  expect(screen.container.querySelectorAll("li")).toHaveLength(2);
  expect(screen.container.querySelectorAll("[data-favicon]")).toHaveLength(2);
  await expect.element(screen.getByText("Videos", { exact: true })).toBeVisible();
  await expect.element(screen.getByText("GitHub", { exact: true })).toBeVisible();
  await expect.element(screen.getByText(YOUTUBE, { exact: true })).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Edit Videos", exact: true }))
    .toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Remove GitHub from Essentials", exact: true }))
    .toBeVisible();

  const site = screen.container.querySelector(".site")!;
  expect(getComputedStyle(site).textOverflow).toBe("ellipsis");
  expect(getComputedStyle(site).whiteSpace).toBe("nowrap");
});

test("Edit opens the Edit window of that Essential, the same request as the right-click menu", async () => {
  project();
  const screen = await render(EssentialsList);

  await userEvent.click(screen.getByRole("button", { name: "Edit Videos", exact: true }));

  await expect.poll(() => essentials.editing()).toBe("yt");
  expect(run).not.toHaveBeenCalled();
});

test("Remove sends the right-click menu's Remove from Essentials for that tab", async () => {
  project();
  const screen = await render(EssentialsList);

  await userEvent.click(
    screen.getByRole("button", { name: "Remove Videos from Essentials", exact: true }),
  );

  expect(run).toHaveBeenCalledExactlyOnceWith("yt", "unkeep", null);
});

test("Add puts https:// in front of a bare address and clears the field once native takes it", async () => {
  project();
  const screen = await render(EssentialsList);
  const field = screen.getByRole("textbox");

  await userEvent.fill(field, " example.com/docs ");
  await userEvent.click(screen.getByRole("button", { name: "Add", exact: true }));

  await expect.poll(() => add.mock.calls.length).toBe(1);
  expect(add).toHaveBeenCalledExactlyOnceWith("https://example.com/docs");
  await expect.element(field).toHaveValue("");
});

test("an address that is already an Essential is named at the field and not sent", async () => {
  project();
  const screen = await render(EssentialsList);

  await userEvent.fill(screen.getByRole("textbox"), "www.youtube.com/");
  await userEvent.click(screen.getByRole("button", { name: "Add", exact: true }));

  await expect
    .element(screen.getByText("This site is already an Essential.", { exact: true }))
    .toBeVisible();
  expect(add).not.toHaveBeenCalled();
  await expect.element(screen.getByRole("textbox")).toHaveValue("www.youtube.com/");
});

test("an address native refuses is named invalid at the field, marked, and kept in the field", async () => {
  native.accept = false;
  project();
  const screen = await render(EssentialsList);

  await userEvent.fill(screen.getByRole("textbox"), "ftp://example.com");
  await userEvent.click(screen.getByRole("button", { name: "Add", exact: true }));

  await expect.element(screen.getByText(REFUSED, { exact: true })).toBeVisible();
  expect(add).toHaveBeenCalledExactlyOnceWith("ftp://example.com");
  await expect.element(screen.getByRole("textbox")).toHaveValue("ftp://example.com");
  expect(screen.container.querySelector("input")!.getAttribute("aria-invalid")).toBe("true");
});

test("a message at the field takes room that is already kept, so the list below does not move", async () => {
  native.accept = false;
  project();
  const screen = await render(EssentialsList);
  const list = screen.container.querySelector("ul")!;
  const submit = screen.container.querySelector("form button")!;
  const before = {
    list: list.getBoundingClientRect().top,
    submit: submit.getBoundingClientRect().top,
  };

  await userEvent.fill(screen.getByRole("textbox"), "ftp://example.com");
  await userEvent.click(screen.getByRole("button", { name: "Add", exact: true }));

  await expect.element(screen.getByText(REFUSED, { exact: true })).toBeVisible();
  expect(list.getBoundingClientRect().top).toBe(before.list);
  expect(submit.getBoundingClientRect().top).toBe(before.submit);
});

test("a private window lists no Essentials, shows the empty message and offers no Add", async () => {
  project(["yt", "gh"], { id: "private", name: "Private", kind: "incognito" });
  const screen = await render(EssentialsList);

  await expect
    .element(screen.getByText("No Essentials in this space yet.", { exact: true }))
    .toBeVisible();
  expect(screen.container.querySelector("li")).toBeNull();
  expect(screen.container.querySelector("input")).toBeNull();
  expect(screen.container.querySelector("form")).toBeNull();
});

test("no Essentials in this space shows the empty message and keeps the Add field", async () => {
  project([]);
  const screen = await render(EssentialsList);

  await expect
    .element(screen.getByText("No Essentials in this space yet.", { exact: true }))
    .toBeVisible();
  expect(screen.container.querySelector("li")).toBeNull();
  await expect.element(screen.getByRole("textbox")).toBeVisible();
});
