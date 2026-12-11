import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import "$styles/global.css";
import { tabFixture } from "$shared/testing/fixtures";
import type { TabView } from "$shared/ipc/bindings";
import TabRow from "../components/TabRow.svelte";

const SLEEPING: TabView["availability"] = { state: "sleeping" };

function row(tab: TabView, active = false) {
  const props = {
    tab,
    active,
    splitCandidate: false,
    onSelect: vi.fn(),
    onClose: vi.fn(),
    onContextMenu: vi.fn(),
    onPointerDown: vi.fn(),
    onPointerMove: vi.fn(),
    onPointerUp: vi.fn(),
    onPointerCancel: vi.fn(),
  };
  return { props, screen: render(TabRow, props) };
}

const rowOf = (container: Element) => container.querySelector<HTMLElement>(".browse-tab")!;
const markOf = (container: Element) => container.querySelector<HTMLElement>(".favicon")!;
const box = (element: Element) => {
  const r = element.getBoundingClientRect();
  return [r.x, r.y, r.width, r.height];
};

test("a sleeping tab is dimmed and an awake one is not", async () => {
  const asleep = await row(tabFixture({ id: "a", title: "Docs", availability: SLEEPING })).screen;
  expect(rowOf(asleep.container).getAttribute("data-asleep")).toBe("true");
  await expect.poll(() => getComputedStyle(markOf(asleep.container)).opacity).toBe("0.55");

  const awake = await row(tabFixture({ id: "b", title: "Mail" })).screen;
  expect(rowOf(awake.container).hasAttribute("data-asleep")).toBe(false);
  expect(getComputedStyle(markOf(awake.container)).opacity).toBe("1");

  // Waiting for room is a different state from being asleep.
  const waiting = await row(
    tabFixture({
      id: "c",
      title: "Wait",
      availability: { state: "waiting_for_capacity", url: "https://wait.example/" },
    }),
  ).screen;
  expect(rowOf(waiting.container).hasAttribute("data-asleep")).toBe(false);
});

test("a frozen tab is dimmed like a sleeping one and wakes on select (DEC-080)", async () => {
  const { props, screen } = row(
    tabFixture({ id: "f", title: "Frozen", availability: { state: "frozen" } }),
  );
  const view = await screen;
  expect(rowOf(view.container).getAttribute("data-asleep")).toBe("true");
  await expect.poll(() => getComputedStyle(markOf(view.container)).opacity).toBe("0.55");
  await userEvent.click(view.getByRole("button", { name: "Frozen", exact: true }));
  expect(props.onSelect).toHaveBeenCalledOnce();
  expect(props.onSelect.mock.calls[0]![0]).toBe("f");
});

test("the current tab is never dimmed, even if it is marked sleeping", async () => {
  const { screen } = row(tabFixture({ id: "a", title: "Docs", availability: SLEEPING }), true);
  const view = await screen;
  expect(rowOf(view.container).hasAttribute("data-asleep")).toBe(false);
  expect(getComputedStyle(markOf(view.container)).opacity).toBe("1");
});

test("a sleeping tab wakes by being selected, like any other row", async () => {
  const { props, screen } = row(tabFixture({ id: "a", title: "Docs", availability: SLEEPING }));
  const view = await screen;
  await userEvent.click(view.getByRole("button", { name: "Docs", exact: true }));
  expect(props.onSelect).toHaveBeenCalledOnce();
  expect(props.onSelect.mock.calls[0]![0]).toBe("a");
});

test("dimming a tab moves nothing: the row and its title keep their boxes", async () => {
  const awake = await row(tabFixture({ id: "a", title: "Docs" })).screen;
  const asleep = await row(tabFixture({ id: "b", title: "Docs", availability: SLEEPING })).screen;
  const label = (container: Element) =>
    container.querySelector<HTMLElement>("[data-zephium-tab-label]")!;
  expect(box(rowOf(asleep.container))[2]).toBe(box(rowOf(awake.container))[2]);
  expect(box(rowOf(asleep.container))[3]).toBe(box(rowOf(awake.container))[3]);
  expect(box(label(asleep.container))[2]).toBe(box(label(awake.container))[2]);
  expect(box(markOf(asleep.container)).slice(2)).toEqual(box(markOf(awake.container)).slice(2));
});
