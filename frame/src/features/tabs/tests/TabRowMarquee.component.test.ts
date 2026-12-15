import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { tabFixture } from "$shared/testing/fixtures";
import TabRow from "../components/TabRow.svelte";

function mountInSidebar(title: string, active: boolean, grouped = false) {
  const host = document.createElement("ul");
  host.style.width = "220px";
  host.style.listStyle = "none";
  host.style.margin = "0";
  host.style.padding = "0";
  document.body.append(host);

  const rendered = render(TabRow, {
    target: host,
    props: {
      tab: tabFixture({ title }),
      active,
      grouped,
      closable: true,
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

  return {
    host,
    rendered,
    cleanup() {
      host.remove();
    },
  };
}

function box(element: Element) {
  const r = element.getBoundingClientRect();
  return [r.x, r.y, r.width, r.height];
}

function translateX(element: Element | null): number {
  if (!element) return 0;
  const transform = getComputedStyle(element).transform;
  if (!transform || transform === "none") return 0;
  return new DOMMatrix(transform).m41;
}

test("row and label rectangles stay identical before, during, and after marquee scroll", async () => {
  const { host, rendered, cleanup } = mountInSidebar(
    "A deliberately long tab title that must scroll inside the expanded sidebar",
    false,
  );
  try {
    await rendered;
    const row = host.querySelector<HTMLElement>("[data-zephium-tab-id]")!;
    const label = host.querySelector<HTMLElement>("[data-zephium-tab-label]")!;

    const before = { row: box(row), label: box(label) };
    expect(host.querySelector(".tab-label-track")).toBeNull();

    await userEvent.hover(row);
    await expect
      .poll(() => translateX(host.querySelector(".tab-label-track")), { timeout: 2500 })
      .toBeLessThan(-2);
    const during = { row: box(row), label: box(label) };
    expect(during).toEqual(before);

    await userEvent.unhover(row);
    await expect.poll(() => host.querySelector(".tab-label-track"), { timeout: 1000 }).toBeNull();
    const after = { row: box(row), label: box(label) };
    expect(after).toEqual(before);
  } finally {
    cleanup();
  }
});

test("a split pane in front rests on the start of its title and scrolls only on hover", async () => {
  const { host, rendered, cleanup } = mountInSidebar(
    "Example Domain with a long title that overflows",
    true,
    true,
  );
  try {
    host.style.width = "120px";
    await rendered;
    const row = host.querySelector<HTMLElement>("[data-zephium-tab-id]")!;
    const label = host.querySelector<HTMLElement>("[data-zephium-tab-label]")!;

    await new Promise((done) => setTimeout(done, 1500));
    expect(host.querySelector(".tab-label-track")).toBeNull();

    const before = { row: box(row), label: box(label) };

    await userEvent.hover(row);
    await expect
      .poll(() => translateX(host.querySelector(".tab-label-track")), { timeout: 2500 })
      .toBeLessThan(-2);
    const during = { row: box(row), label: box(label) };
    expect(during).toEqual(before);

    await userEvent.unhover(row);
    await expect.poll(() => host.querySelector(".tab-label-track"), { timeout: 1000 }).toBeNull();
    const after = { row: box(row), label: box(label) };
    expect(after).toEqual(before);
  } finally {
    cleanup();
  }
});

test("long German and Russian titles scroll on the active tab, while a short title does not", async () => {
  const longGerman =
    "Einstellungen für Datenschutzerklärung und Benachrichtigungsverwaltung im Browser";
  const longRussian = "Настройки конфиденциальности, уведомлений и синхронизации вкладок браузера";

  for (const title of [longGerman, longRussian]) {
    const { host, rendered, cleanup } = mountInSidebar(title, true);
    try {
      await rendered;
      await expect
        .poll(() => translateX(host.querySelector(".tab-label-track")), { timeout: 2500 })
        .toBeLessThan(-2);
    } finally {
      cleanup();
    }
  }

  const short = mountInSidebar("Docs", true);
  try {
    await short.rendered;
    await new Promise((done) => setTimeout(done, 1200));
    expect(short.host.querySelector(".tab-label-track")).toBeNull();
  } finally {
    short.cleanup();
  }
});

test("RTL direction scrolls in the opposite direction", async () => {
  document.documentElement.dir = "rtl";
  const { host, rendered, cleanup } = mountInSidebar(
    "عنوان طويل جدا لصفحة ويب يجب أن يتحرك في الاتجاه المعاكس داخل الشريط الجانبي",
    true,
  );
  try {
    await rendered;
    await expect
      .poll(() => translateX(host.querySelector(".tab-label-track")), { timeout: 2500 })
      .toBeGreaterThan(2);
  } finally {
    document.documentElement.dir = "ltr";
    cleanup();
  }
});

test("prefers-reduced-motion produces no transform", async () => {
  const originalMatchMedia = window.matchMedia.bind(window);
  const spy = vi.spyOn(window, "matchMedia").mockImplementation((query: string) => {
    if (query === "(prefers-reduced-motion: reduce)") {
      return {
        matches: true,
        media: query,
        onchange: null,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      } as unknown as MediaQueryList;
    }
    return originalMatchMedia(query);
  });

  const { host, rendered, cleanup } = mountInSidebar(
    "A very long tab title that must not animate when reduced motion is enabled",
    true,
  );
  try {
    await rendered;
    await new Promise((done) => setTimeout(done, 1200));
    expect(host.querySelector(".tab-label-track")).toBeNull();
  } finally {
    spy.mockRestore();
    cleanup();
  }
});
