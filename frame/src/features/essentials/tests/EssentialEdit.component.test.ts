import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import "$styles/global.css";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { emitNativeEvent } from "$shared/testing/native-events";
import type { SidebarNodeView } from "$shared/ipc/bindings";
import { operations } from "$domain/operations";
import { essentials, tabs } from "$domain/tabs";
import EssentialEdit from "../components/EssentialEdit.svelte";
import { native } from "./essentials-native";

vi.mock("$shared/ipc/bindings", async () => (await import("./essentials-native")).bindings());

const START = "https://www.youtube.com/";
const PAGE = "https://www.youtube.com/watch?v=1";
let clock = Date.now();

beforeEach(async () => {
  await tabs.init();
  const stamp = revision((clock += 1));
  emitNativeEvent("itemsChanged", {
    projection_revision: stamp,
    profile: null,
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes: [
      { id: "yt", parent_id: null, section: "favorites", kind: { type: "tab", tab_id: "yt" } },
    ] as SidebarNodeView[],
    tabs: [
      tabFixture({
        id: "yt",
        title: "A video",
        url: PAGE,
        projection_revision: stamp,
        essential: { start_url: START, name: "Videos" },
      }),
    ],
    active: "yt",
    split_group: null,
  });
  essentials.openEdit("yt");
});

afterEach(async () => {
  await cleanup();
  essentials.closeEdit();
  tabs.dispose();
  operations.dispose();
  native.accept = true;
  native.operationId = null;
  native.edit.mockClear();
});

async function open() {
  const screen = await render(EssentialEdit);
  const [name, address] = screen.container.querySelectorAll("input");
  return { screen, name: name!, address: address! };
}

test("the fields are filled and Save sends exactly what was typed", async () => {
  const { screen, name, address } = await open();
  expect(name.value).toBe("Videos");
  expect(address.value).toBe(START);

  await userEvent.fill(name, "Tube");
  await userEvent.fill(address, "https://youtube.com/feed");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));

  expect(native.edit).toHaveBeenCalledExactlyOnceWith("yt", "Tube", "https://youtube.com/feed");
  await expect.poll(() => essentials.editing()).toBeNull();
});

test("a saved change that is still being drawn closes the window", async () => {
  await operations.init();
  native.operationId = "0000000000000e01";
  const { screen } = await open();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));

  emitNativeEvent("operationProcessed", {
    operation_id: native.operationId,
    outcome: "deferred",
    reason: "native_work_pending",
  });

  await expect.poll(() => essentials.editing()).toBeNull();
});

test("a refused address is explained, moves nothing and keeps the window", async () => {
  native.accept = false;
  const { screen, address } = await open();
  const footer = screen.container.querySelector("footer")!;
  await userEvent.fill(address, "ftp://example.com");
  const before = footer.getBoundingClientRect().top;

  await userEvent.keyboard("{Enter}");

  await expect.element(screen.getByText(/starts with http/u)).toBeVisible();
  expect(essentials.editing()).toBe("yt");
  expect(footer.getBoundingClientRect().top).toBe(before);
});

test("Use current page takes the open page's address", async () => {
  const { screen, address } = await open();
  const use = screen.getByRole("button", { name: "Use current page" });

  await userEvent.click(use);

  expect(address.value).toBe(PAGE);
  await expect.element(use).toBeDisabled();
});

test("Escape closes without a change", async () => {
  const { address } = await open();
  await userEvent.fill(address, "https://example.com/");

  await userEvent.keyboard("{Escape}");

  await expect.poll(() => essentials.editing()).toBeNull();
  expect(native.edit).not.toHaveBeenCalled();
});
