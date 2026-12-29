import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import "$shared/ui/Menu/surface.css";
import type { FreeCopyV1 } from "$shared/ipc/bindings";
import SiteDetailsBody from "../components/SiteDetailsBody.svelte";
import type { SitePage } from "../lib/address-model";

const native = vi.hoisted(() => ({
  tab: "one",
  find: vi.fn<(tab: string) => Promise<FreeCopyV1>>(),
  open: vi.fn(async (..._args: unknown[]) => ({ accepted: true, operation_id: null })),
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "profile" }), activeId: () => native.tab },
}));
vi.mock("$domain/permissions", () => ({
  sitePermissions: { list: async () => null, set: async () => true },
  mediaDevices: { get: async () => null, set: async () => true },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    freeCopyFind: native.find,
    browserOpenUrl: native.open,
    siteBoostGet: async () => ({ site: null, force_dark: false, font: "default" as const }),
  });
});

const ARTICLE = "https://journal.example/article";
const COPY = "https://repo.example/a.pdf";

function pageOf(over: Partial<SitePage> = {}): SitePage {
  return {
    url: ARTICLE,
    security: "secure",
    warning: null,
    capture: null,
    privateWindow: false,
    zoom: null,
    standardZoom: 100,
    ...over,
  };
}

/** An answer the test gives when it chooses to. */
function pending() {
  let give!: (answer: FreeCopyV1) => void;
  native.find.mockReturnValueOnce(new Promise((resolve) => (give = resolve)));
  return (answer: FreeCopyV1) => give(answer);
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 50));

beforeEach(() => {
  native.tab = "one";
});
afterEach(() => {
  vi.clearAllMocks();
});

async function panel(page = pageOf()) {
  const screen = await render(SiteDetailsBody, { page, open: true });
  // The panel's width at the default column, so long texts wrap as they would.
  screen.container.style.inlineSize = "228px";
  return screen;
}

test("nothing is asked before the click, and the line says what a click does", async () => {
  const screen = await panel();
  const line = screen.getByRole("button", { name: "Find a free copy" });
  await expect.element(line).toBeVisible();
  await expect.element(line).toHaveAttribute("title", expect.stringContaining("OpenAlex"));
  await settle();
  expect(native.find).not.toHaveBeenCalled();
});

test("a found copy opens in a new tab", async () => {
  native.find.mockResolvedValueOnce({ kind: "found", url: COPY });
  const screen = await panel();
  await screen.getByRole("button", { name: "Find a free copy" }).click();
  await expect.poll(() => native.open.mock.calls).toEqual([[COPY, true]]);
  expect(native.find).toHaveBeenCalledExactlyOnceWith("one");
  await expect.element(screen.getByRole("button", { name: "Find a free copy" })).toBeVisible();
});

for (const [kind, text] of [
  ["none", "No free legal copy was found."],
  ["no_article", /article number/u],
  ["failed", /did not work/u],
] as const) {
  test(`${kind} is said in the same line, and nothing moves`, async () => {
    const give = pending();
    const screen = await panel();
    const clear = () =>
      screen
        .getByRole("button", { name: "Clear data for this site…" })
        .element()
        .getBoundingClientRect().top;
    const before = clear();
    await screen.getByRole("button", { name: "Find a free copy" }).click();
    expect(clear()).toBe(before);
    give({ kind });
    await expect.element(screen.getByRole("button", { name: text })).toBeVisible();
    expect(clear()).toBe(before);
    expect(native.open).not.toHaveBeenCalled();
  });
}

test("while it looks, a second click asks nothing", async () => {
  const give = pending();
  const screen = await panel();
  await screen.getByRole("button", { name: "Find a free copy" }).click();
  const searching = screen.getByRole("button", { name: "Looking for a free copy" });
  await expect.element(searching).toHaveAttribute("aria-disabled", "true");
  await searching.click({ force: true });
  expect(native.find).toHaveBeenCalledOnce();
  give({ kind: "none" });
});

test("an answer after the person changed the tab is dropped", async () => {
  const give = pending();
  const screen = await panel();
  await screen.getByRole("button", { name: "Find a free copy" }).click();
  native.tab = "two";
  give({ kind: "found", url: COPY });
  await settle();
  expect(native.open).not.toHaveBeenCalled();
});

test("an answer after the page changed is dropped, and the new page starts fresh", async () => {
  const give = pending();
  const screen = await panel();
  await screen.getByRole("button", { name: "Find a free copy" }).click();
  await screen.rerender({ page: pageOf({ url: "https://journal.example/other" }), open: true });
  await expect.element(screen.getByRole("button", { name: "Find a free copy" })).toBeVisible();
  give({ kind: "found", url: COPY });
  await settle();
  expect(native.open).not.toHaveBeenCalled();
  await expect.element(screen.getByRole("button", { name: "Find a free copy" })).toBeVisible();
});

test("a private window and a page that is no website have no such line", async () => {
  for (const page of [pageOf({ privateWindow: true }), pageOf({ url: "zephium://settings" })]) {
    const screen = await panel(page);
    await expect
      .element(screen.getByRole("button", { name: "Find a free copy" }))
      .not.toBeInTheDocument();
    screen.unmount();
  }
});
