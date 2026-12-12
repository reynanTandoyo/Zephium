import { expect, test, vi } from "vitest";
import { flushSync } from "svelte";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { tabFixture, revision } from "$shared/testing/fixtures";
import { emitNativeEvent } from "$shared/testing/native-events";
import { events } from "$shared/ipc/native-events";
import { favicons } from "$domain/favicons";
import TabRow from "../components/TabRow.svelte";

test("presentation sentinels expose the exact title and revision synchronously", async () => {
  const tab = tabFixture({ title: "  <img onerror=unsafe()> & title  " });
  const screen = await render(TabRow, {
    tab,
    active: true,
    splitCandidate: false,
    onSelect: vi.fn(),
    onClose: vi.fn(),
    onContextMenu: vi.fn(),
    onPointerDown: vi.fn(),
    onPointerMove: vi.fn(),
    onPointerUp: vi.fn(),
    onPointerCancel: vi.fn(),
  });
  const row = screen.container.querySelector("[data-zephium-tab-id]")!;
  expect(row.getAttribute("data-zephium-tab-id")).toBe(tab.id);
  expect(row.getAttribute("data-zephium-tab-url")).toBe(tab.url);
  expect(row.getAttribute("data-zephium-projection-revision")).toBe(tab.projection_revision);
  const label = row.querySelector("[data-zephium-tab-label]")!;
  expect(label.textContent).toBe(tab.title);
  expect(label.childElementCount).toBe(0);
  // Validate the production scoped transport, including synchronous delivery.
  const received = vi.fn();
  const stop = await events.presentationTab.listen(received);
  const next = {
    tab: { ...tab, title: "Changed", projection_revision: revision(2) },
    active: tab.id,
  };
  flushSync(() => emitNativeEvent("presentationTab", next));
  expect(received).toHaveBeenCalledExactlyOnceWith({ payload: next });
  stop();
  emitNativeEvent("presentationTab", next);
  expect(received).toHaveBeenCalledTimes(1);
});

test("close buttons show on hover by default and on every row when chosen", async () => {
  const host = document.createElement("div");
  document.body.append(host);
  await render(TabRow, {
    target: host,
    props: {
      tab: tabFixture(),
      active: false,
      splitCandidate: false,
      onSelect: vi.fn(),
      onClose: vi.fn(),
      onContextMenu: vi.fn(),
      onPointerDown: vi.fn(),
      onPointerMove: vi.fn(),
      onPointerUp: vi.fn(),
      onPointerCancel: vi.fn(),
    },
  });
  const close = host.querySelector<HTMLElement>(".tab-close")!;
  const shown = () => getComputedStyle(close).opacity;
  await expect.poll(shown).toBe("0");
  host.dataset.closeButtons = "always";
  await expect.poll(shown).toBe("1");
  host.remove();
});

function renderRow(closable: boolean) {
  const tab = tabFixture({ title: "Docs" });
  const props = {
    tab,
    active: false,
    closable,
    splitCandidate: false,
    onSelect: vi.fn(),
    onClose: vi.fn(),
    onContextMenu: vi.fn(),
    onPointerDown: vi.fn(),
    onPointerMove: vi.fn(),
    onPointerUp: vi.fn(),
    onPointerCancel: vi.fn(),
  };
  return { tab, props, screen: render(TabRow, props) };
}

test("a middle-click closes a row that has a close button, and only that", async () => {
  const { tab, props, screen } = renderRow(true);
  const row = (await screen).getByRole("button", { name: "Docs", exact: true });
  await userEvent.click(row, { button: "middle" });
  expect(props.onClose).toHaveBeenCalledExactlyOnceWith(tab.id);
  expect(props.onSelect).not.toHaveBeenCalled();
  await userEvent.click(row, { button: "right" });
  expect(props.onClose).toHaveBeenCalledTimes(1);
});

test("a middle press does not start autoscroll", async () => {
  const { screen } = renderRow(true);
  const row = (await screen).getByRole("button", { name: "Docs", exact: true }).element();
  const press = (button: number) => {
    const event = new MouseEvent("mousedown", { button, bubbles: true, cancelable: true });
    row.dispatchEvent(event);
    return event.defaultPrevented;
  };
  expect(press(1)).toBe(true);
  expect(press(0)).toBe(false);
});

for (const dir of ["ltr", "rtl"] as const) {
  test(`hovering a row does not resize its label or move the row (${dir}, long title)`, async () => {
    document.documentElement.dir = dir;
    try {
      const screen = await render(TabRow, {
        tab: tabFixture({
          title: "Eine sehr lange deutsche Überschrift, die niemals in die Zeile passt Привет мир",
        }),
        active: false,
        closable: true,
        splitCandidate: false,
        onSelect: vi.fn(),
        onClose: vi.fn(),
        onContextMenu: vi.fn(),
        onPointerDown: vi.fn(),
        onPointerMove: vi.fn(),
        onPointerUp: vi.fn(),
        onPointerCancel: vi.fn(),
      });
      const row = screen.container.querySelector<HTMLElement>("[data-zephium-tab-id]")!;
      const label = row.querySelector<HTMLElement>("[data-zephium-tab-label]")!;
      const box = (element: Element) => {
        const r = element.getBoundingClientRect();
        return [r.x, r.y, r.width, r.height];
      };
      const before = { row: box(row), label: box(label) };
      await userEvent.hover(row);
      await expect
        .poll(() => getComputedStyle(label).getPropertyValue("--label-reserve").trim())
        .toBe("22px");
      await new Promise((done) => setTimeout(done, 300));
      // The room for the close control is made by the fade, not by width.
      expect({ row: box(row), label: box(label) }).toEqual(before);
    } finally {
      document.documentElement.dir = "ltr";
    }
  });
}

test("a middle-click leaves a pinned row open", async () => {
  const { props, screen } = renderRow(false);
  await userEvent.click((await screen).getByRole("button", { name: "Docs", exact: true }), {
    button: "middle",
  });
  expect(props.onClose).not.toHaveBeenCalled();
});

// T-778: an extension's own page wears the extension's icon, which native
// sends as one fixed 32x32 raster under the extension's key, like any favicon.
test("an extension's own page wears the raster native sends for its extension", async () => {
  await favicons.init();
  const key = "chrome-extension://nngceckbapebfimnlniiiahkandclblb";
  try {
    const screen = await render(TabRow, {
      tab: tabFixture({
        title: "Bitwarden",
        url: `${key}/popup/index.html`,
        icon: { origin: key, revision: "ext-1" },
      }),
      active: false,
      splitCandidate: false,
      onSelect: vi.fn(),
      onClose: vi.fn(),
      onContextMenu: vi.fn(),
      onPointerDown: vi.fn(),
      onPointerMove: vi.fn(),
      onPointerUp: vi.fn(),
      onPointerCancel: vi.fn(),
    });
    const icon = screen.container.querySelector("[data-favicon]")!;
    // Until the pixels arrive, an extension's mark stands in, not a site's globe.
    expect(icon.querySelector(".favicon-fallback svg")).not.toBeNull();
    expect(icon.querySelector("canvas")).toBeNull();

    emitNativeEvent("favicons", {
      surface: "chrome",
      profile_id: "p",
      entries: [{ origin: key, revision: "ext-1", rgba: btoa("\u0007".repeat(32 * 32 * 4)) }],
    });
    await expect.poll(() => icon.querySelector("canvas")).not.toBeNull();
    expect(icon.querySelector(".favicon-fallback")).toBeNull();
  } finally {
    favicons.dispose();
  }
});
