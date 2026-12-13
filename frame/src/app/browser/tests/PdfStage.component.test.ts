import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { tabFixture, revision } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import { findInPage } from "$features/address";
import Shell from "../Shell.svelte";
import { preloadWorkStage } from "./work-stage";

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
vi.mock("$features/pdf", () => ({ loadPdfViewer: () => import("./PdfStub.svelte") }));
await preloadWorkStage();

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    sidebarSetHidden: async () => {},
    mailAccounts: async () => ({ status: "ok", data: [] }),
    pageFind: async () => true,
  });
});

afterEach(() => {
  findInPage.hide();
  uiCommands.dispose();
  surface.dispose();
  tabs.dispose();
  vi.clearAllMocks();
});

let projection = 70;

async function showTab(tab: ReturnType<typeof tabFixture>) {
  await surface.init();
  await uiCommands.init();
  await tabs.init();
  emitNativeEvent("itemsChanged", {
    projection_revision: revision((projection += 1)),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
  return render(Shell);
}

test("a web page that answered with a PDF shows Zephium's reader where the page stood (T-812)", async () => {
  const tab = tabFixture({ id: "tab-pdf", url: "https://example.com/report.pdf", pdf: 3 });
  const screen = await showTab(tab);
  await expect
    .poll(() => screen.container.querySelector(".content-pane [data-pdf-stub]")?.textContent)
    .toBe(`${tab.id} 3`);
  // Find belongs to the reader there, not to the hidden page (T-814).
  emitNativeEvent("uiCommand", "find.show");
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(findInPage.isOpen()).toBe(false);
});

test("a tab without a PDF keeps the page's own find", async () => {
  const tab = tabFixture({ id: "tab-web", url: "https://example.com/" });
  const screen = await showTab(tab);
  expect(screen.container.querySelector("[data-pdf-stub]")).toBeNull();
  emitNativeEvent("uiCommand", "find.show");
  await expect.poll(() => findInPage.isOpen()).toBe(true);
});

test("a PDF opened from this computer is the reader's own page (T-815)", async () => {
  const tab = tabFixture({ id: "tab-local", url: null, content: "pdf", title: "notes.pdf" });
  const screen = await showTab(tab);
  emitNativeEvent("uiCommand", "browser.pdf");
  await expect.poll(() => surface.currentPage()).toBe("pdf");
  await expect
    .poll(() => screen.container.querySelector(".stage-page [data-pdf-stub]")?.textContent)
    .toBe(`${tab.id} none`);
});
