import "$styles/global.css";
import { createRawSnippet } from "svelte";
import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import WorkRowMenu from "../components/top/WorkRowMenu.svelte";

beforeEach(async () => {
  await applyLanguage("en");
});

const row = () =>
  createRawSnippet(() => ({
    render: () => '<button type="button" class="work-row">Quarterly plan</button>',
  }));

/** A right click on the row, at a point inside it, the way the browser sends it. */
function rightClick(el: Element) {
  const box = el.getBoundingClientRect();
  el.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: box.left + 12,
      clientY: box.top + 12,
      detail: 1,
    }),
  );
}

test("a right click opens the shared menu with Rename and Archive; each runs its own action", async () => {
  await page.viewport(1000, 600);
  const onrename = vi.fn();
  const onarchive = vi.fn();
  const onrestore = vi.fn();
  const screen = await render(WorkRowMenu, {
    archived: false,
    onrename,
    onarchive,
    onrestore,
    children: row(),
  });
  rightClick(screen.container.querySelector(".work-row")!);
  await expect.element(page.getByRole("menuitem", { name: "Rename" })).toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: "Archive Work" })).toBeVisible();
  expect(page.getByRole("menuitem", { name: "Restore" }).elements()).toHaveLength(0);
  expect(document.querySelector("[data-context-menu]")).not.toBeNull();

  await page.getByRole("menuitem", { name: "Rename" }).click();
  await expect.poll(() => onrename.mock.calls.length).toBe(1);
  expect(onarchive).not.toHaveBeenCalled();

  rightClick(screen.container.querySelector(".work-row")!);
  await expect.element(page.getByRole("menuitem", { name: "Archive Work" })).toBeVisible();
  await page.getByRole("menuitem", { name: "Archive Work" }).click();
  await expect.poll(() => onarchive.mock.calls.length).toBe(1);
  expect(onrename).toHaveBeenCalledTimes(1);
  expect(onrestore).not.toHaveBeenCalled();
  await screen.unmount();
});

test("an archived row offers Restore instead of Archive, and Restore runs its own action", async () => {
  await page.viewport(1000, 600);
  const onrename = vi.fn();
  const onarchive = vi.fn();
  const onrestore = vi.fn();
  const screen = await render(WorkRowMenu, {
    archived: true,
    onrename,
    onarchive,
    onrestore,
    children: row(),
  });
  rightClick(screen.container.querySelector(".work-row")!);
  await expect.element(page.getByRole("menuitem", { name: "Restore" })).toBeVisible();
  expect(page.getByRole("menuitem", { name: "Archive Work" }).elements()).toHaveLength(0);

  await page.getByRole("menuitem", { name: "Restore" }).click();
  await expect.poll(() => onrestore.mock.calls.length).toBe(1);
  expect(onarchive).not.toHaveBeenCalled();
  expect(onrename).not.toHaveBeenCalled();
  await screen.unmount();
});

test("a busy row does not open its menu", async () => {
  await page.viewport(1000, 600);
  const screen = await render(WorkRowMenu, {
    archived: false,
    disabled: true,
    onrename: vi.fn(),
    onarchive: vi.fn(),
    onrestore: vi.fn(),
    children: row(),
  });
  rightClick(screen.container.querySelector(".work-row")!);
  await new Promise<void>((done) =>
    requestAnimationFrame(() => requestAnimationFrame(() => done())),
  );
  expect(document.querySelector("[data-context-menu]")).toBeNull();
  await screen.unmount();
});
