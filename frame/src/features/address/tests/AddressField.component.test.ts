import { afterEach, expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { preferences } from "$domain/preferences";
import { uiCommands } from "$domain/ui-commands";
import * as m from "$shared/i18n/messages";
import AddressFieldHost from "./AddressFieldHost.svelte";

const native = vi.hoisted(() => ({
  defaultZoom: "100",
  page: null as string | null,
  edit: vi.fn(async () => true),
  answer: vi.fn(async () => ({ accepted: true, operation_id: null })),
}));

vi.mock("$domain/surface", async (original) => {
  const real = await original<typeof import("$domain/surface")>();
  return { surface: { ...real.surface, currentPage: () => native.page } };
});
vi.mock("$domain/permissions", () => ({
  sitePermissions: { list: async () => null, set: async () => true },
  mediaDevices: { get: async () => null, set: async () => false },
}));
vi.mock("$domain/blocker", async (original) => ({
  ...(await original<typeof import("$domain/blocker")>()),
  blocker: {
    status: () => ({ protection: "unavailable", applied_enabled: null, site: null }),
    refresh: async () => {},
  },
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    searchShortcutDefaults: async () => [
      {
        id: "youtube",
        name: "YouTube",
        keywords: ["yt"],
        domain: "youtube.com",
        enabled: true,
        search_url: "https://youtube.com/?q={query}",
        home_url: "https://youtube.com/",
        suggestions: null,
      },
    ],
    tabsBootstrap: async () => {},
    runCommand: async () => ({ accepted: true, operation_id: null }),
    launcherEdit: native.edit,
    tabsAnswerPageRequest: native.answer as never,
    settingGet: async (key: string) => (key === "zoom.default" ? native.defaultZoom : null),
  });
});

// The store keeps the newest projection it admitted across tests, so a stamp
// that follows the clock can land behind the last test's when tests run fast.
let clock = Date.now();
const stamp = () => revision((clock += 1));

afterEach(() => {
  tabs.dispose();
  preferences.dispose();
  native.defaultZoom = "100";
  native.page = null;
  native.edit.mockClear();
});

async function field(
  props: { compact?: boolean; plainTrailing?: boolean } = {},
  overrides: Partial<Parameters<typeof tabFixture>[0]> = {},
  target?: HTMLElement,
) {
  await tabs.init();
  const tab = tabFixture({
    projection_revision: stamp(),
    url: "https://www.wikipedia.org/wiki/Premium",
    ...overrides,
  });
  emitNativeEvent("itemsChanged", {
    projection_revision: stamp(),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
  const screen = await render(AddressFieldHost, target ? { target, props } : props);
  const input = screen.container.querySelector<HTMLInputElement>("[data-zephium-address]")!;
  return { screen, input };
}

test("a click on a page's address edits it here, and only the shortcut opens the launcher", async () => {
  const { screen, input } = await field();
  await screen.getByRole("textbox", { name: /address/iu }).click();
  expect(document.activeElement).toBe(input);
  await expect.poll(() => input.value).toBe("https://www.wikipedia.org/wiki/Premium");
  expect(native.edit).not.toHaveBeenCalled();
});

test("a refused page over the last one shows its own address, without the last page's lock", async () => {
  const { screen, input } = await field(
    {},
    {
      failure: {
        url: "https://blocked-badware.test/win",
        reason: "blocked",
        can_continue: false,
        certificate: null,
        blocked: "badware",
        covers_page: true,
      },
    },
  );
  expect(input.value).toBe("blocked-badware.test");
  // No site to describe: the lock and site details belong to a loaded page.
  expect(screen.container.querySelector("[data-trailing]")?.textContent).toBe("null");
  input.focus();
  await expect.poll(() => input.value).toBe("https://blocked-badware.test/win");
});

test("a first page that could not open keeps its address in the field", async () => {
  const { input } = await field(
    {},
    { url: null, failure: { url: "http://localtest.me/", reason: "unreachable" } },
  );
  expect(input.value).toBe("localtest.me");
  input.focus();
  await expect.poll(() => input.value).toBe("http://localtest.me/");
});

test("the location shortcut on a refused page edits the refused address", async () => {
  await uiCommands.init();
  await field(
    {},
    {
      failure: {
        url: "https://blocked-badware.test/win",
        reason: "blocked",
        can_continue: true,
        certificate: null,
        blocked: "badware",
        covers_page: true,
      },
    },
  );
  emitNativeEvent("uiCommand", "url.focus");
  await expect.poll(() => native.edit.mock.calls.length).toBe(1);
  expect(native.edit).toHaveBeenCalledWith(tabs.activeId(), "https://blocked-badware.test/win");
  uiCommands.dispose();
});

test("editing shows the whole address and rests on the host", async () => {
  const { input } = await field();
  expect(input.value).toBe("www.wikipedia.org");
  input.focus();
  await expect.poll(() => input.value).toBe("https://www.wikipedia.org/wiki/Premium");
  input.blur();
  await expect.poll(() => input.value).toBe("www.wikipedia.org");
});

// T-778: an extension's own page is named by its extension, never by its id,
// while editing and the real address still give the whole chrome-extension URL.
test("an extension's own page rests on chrome-extension://<name>, read from its start", async () => {
  const popout = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html#/login";
  const { screen, input } = await field({}, { url: popout, extension_name: "Bitwarden" });
  expect(input.value).toBe("chrome-extension://Bitwarden");
  expect(input.value).not.toContain("nngceckbapeb");
  // Read from its start, so the scheme that says "extension" always shows.
  expect(getComputedStyle(input).direction).toBe("ltr");
  // An extension page has no site to describe and no lock.
  expect(screen.container.querySelector("[data-trailing]")?.textContent).toBe("null");
  input.focus();
  await expect.poll(() => input.value).toBe(popout);
  input.blur();
  await expect.poll(() => input.value).toBe("chrome-extension://Bitwarden");
});

test("an extension named like a site still reads as an extension", async () => {
  const popout = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html";
  const { input } = await field({}, { url: popout, extension_name: "accounts.google.com" });
  expect(input.value).toBe("chrome-extension://accounts.google.com");
  expect(input.value).not.toBe("accounts.google.com");
});

test("without a name from native, an extension page keeps its id, and a web page its host", async () => {
  const popout = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html";
  const { input } = await field({}, { url: popout, extension_name: null });
  expect(input.value).toBe("nngceckbapebfimnlniiiahkandclblb");
  expect(getComputedStyle(input).direction).toBe("rtl");
  tabs.dispose();

  // A name never stands in for a web page's host, whatever native sends.
  const web = await field({}, { extension_name: "Bitwarden" });
  expect(web.input.value).toBe("www.wikipedia.org");
});

test("a press anywhere else in the chrome ends editing", async () => {
  const { input } = await field();
  const elsewhere = document.createElement("div");
  elsewhere.style.cssText = "width:40px;height:40px";
  document.body.append(elsewhere);

  input.focus();
  expect(document.activeElement).toBe(input);
  elsewhere.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  expect(document.activeElement).not.toBe(input);
  await expect.poll(() => input.value).toBe("www.wikipedia.org");
  elsewhere.remove();
});

test("the page taking focus from the chrome ends editing", async () => {
  const { input } = await field();
  input.focus();
  window.dispatchEvent(new Event("blur"));
  expect(document.activeElement).not.toBe(input);
});

test("a native blocked-popup projection is visible without changing the address", async () => {
  const { screen, input } = await field();
  const tab = tabs.activeTab()!;
  emitNativeEvent("tabChanged", {
    ...tab,
    projection_revision: stamp(),
    page_request: { kind: "popup", host: "example.com", site: null },
  });
  const card = screen.getByRole("alertdialog");
  await expect.element(card).toHaveTextContent("Pop-up blocked");
  await expect.element(card).toHaveTextContent("example.com");
  await expect.element(card.getByRole("button", { name: "Open" })).toBeVisible();
  expect(input.value).toBe("www.wikipedia.org");
});

test("a page's link for another app asks before it opens", async () => {
  const { screen } = await field();
  const tab = tabs.activeTab()!;
  emitNativeEvent("tabChanged", {
    ...tab,
    projection_revision: stamp(),
    page_request: { kind: "external_app", site: "zoom.us", scheme: "zoommtg", app: "zoom.us" },
    page_request_serial: 4,
  });
  const card = screen.getByRole("alertdialog");
  await expect.element(card).toHaveTextContent("Open zoom.us?");
  await expect.element(card.getByRole("checkbox")).not.toBeChecked();
  await card.getByRole("button", { name: "Cancel" }).click();
  expect(native.answer).toHaveBeenLastCalledWith(tab.id, 4, "dismiss");
});

test("a page that stopped responding offers to wait or reload", async () => {
  const { screen } = await field();
  const tab = tabs.activeTab()!;
  emitNativeEvent("tabChanged", {
    ...tab,
    projection_revision: stamp(),
    page_request: { kind: "unresponsive" },
  });
  const card = screen.getByRole("alertdialog");
  await expect.element(card).toHaveTextContent("This page isn't responding");
  await expect.element(card.getByRole("button", { name: "Wait" })).toBeVisible();
  await expect.element(card.getByRole("button", { name: "Reload" })).toBeVisible();
  emitNativeEvent("tabChanged", {
    ...tab,
    projection_revision: stamp(),
    page_request: null,
  });
  await expect.element(screen.getByRole("alertdialog")).not.toBeInTheDocument();
});

const told = (screen: { container: Element }) =>
  JSON.parse(screen.container.querySelector("[data-trailing]")?.textContent ?? "undefined");

async function trailed(change: Record<string, unknown> = {}) {
  const { screen, input } = await field();
  if (Object.keys(change).length > 0) {
    emitNativeEvent("tabChanged", {
      ...tabs.activeTab()!,
      projection_revision: stamp(),
      ...change,
    });
  }
  return { screen, input };
}

test("the trailing controls are told about a secure web page, with nothing wrong with it", async () => {
  const { screen } = await trailed();
  expect(told(screen)).toEqual({
    url: "https://www.wikipedia.org/wiki/Premium",
    security: "secure",
    warning: null,
    capture: null,
    privateWindow: false,
    zoom: null,
    standardZoom: 100,
  });
});

test("an unencrypted page, and one past a certificate warning, are told what is wrong", async () => {
  const { screen } = await trailed({ url: "http://example.com/" });
  await expect.poll(() => told(screen).security).toBe("insecure");
  expect(told(screen).warning).toBe("Connection is not encrypted");

  emitNativeEvent("tabChanged", {
    ...tabs.activeTab()!,
    projection_revision: stamp(),
    url: "https://self-signed.example/",
    certificate_exception: true,
  });
  await expect.poll(() => told(screen).security).toBe("untrusted");
  expect(told(screen).warning).toBe("Certificate not trusted. You chose to continue to this site.");
});

test("the page's zoom is passed on with what pages show at by default", async () => {
  native.defaultZoom = "110";
  await preferences.init();
  const { screen } = await trailed({ zoom: 125 });
  await expect.poll(() => told(screen).zoom).toBe(125);
  expect(told(screen).standardZoom).toBe(110);
});

test("a camera in use is told too", async () => {
  const { screen } = await trailed({ capture: { camera: "active", microphone: "none" } });
  await expect.poll(() => told(screen).capture).toEqual({ camera: "active", microphone: "none" });
});

test("a new tab, an internal page and a blank page have no site to be told of", async () => {
  const blank = await pageWithout({ url: null });
  await expect.poll(() => told(blank)).toBeNull();
  blank.unmount();

  const internal = await pageWithout({ url: null, content: "settings" });
  await expect.poll(() => told(internal)).toBeNull();
  internal.unmount();

  const about = await pageWithout({ url: "about:blank" });
  await expect.poll(() => told(about)).toBeNull();
});

test("a page behind Settings has none either, and the rail draws no trailing controls", async () => {
  native.page = "settings";
  const behind = await field();
  await expect.poll(() => told(behind.screen)).toBeNull();
  behind.screen.unmount();

  native.page = null;
  const rail = await field({ compact: true });
  expect(rail.screen.container.querySelector("[data-trailing]")).toBeNull();
});

test("the field itself carries no site glyph and no zoom badge", async () => {
  const { screen } = await trailed({ url: "http://example.com/", zoom: 90 });
  await expect.poll(() => told(screen).zoom).toBe(90);
  await expect
    .element(screen.getByRole("button", { name: /Site information|Page zoom/u }))
    .not.toBeInTheDocument();
});

async function pageWithout(change: Record<string, unknown>) {
  const { screen, input } = await field();
  emitNativeEvent("tabChanged", {
    ...tabs.activeTab()!,
    projection_revision: stamp(),
    ...change,
  });
  await expect.poll(() => input.value).toBe("");
  return screen;
}

// T-968: with Reader and Translate showing, the host takes the free width and
// is not centred in a padding meant for the tray alone.
test("with Reader and Translate showing, the host gets the whole free width", async () => {
  const host = document.createElement("div");
  host.style.cssText = "width:240px;margin:0";
  document.body.append(host);
  const { screen, input } = await field(
    { plainTrailing: true },
    { url: "https://de.wikipedia.org/wiki/Webbrowser" },
    host,
  );
  await expect.element(screen.getByRole("button", { name: m.reader_title() })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: m.translate_title() })).toBeVisible();
  expect(getComputedStyle(input).paddingLeft).toBe("0px");
  expect(input.value).toBe("de.wikipedia.org");
  expect(input.title).toBe("de.wikipedia.org");
  expect(input.scrollWidth).toBeLessThanOrEqual(input.clientWidth);
  host.remove();
});

test("a page without Reader/Translate keeps the centring padding", async () => {
  const blank = await pageWithout({ url: null });
  const input = blank.container.querySelector<HTMLInputElement>("[data-zephium-address]")!;
  // A blank tab starts out editing its address; at rest it centres again.
  input.blur();
  await expect.poll(() => getComputedStyle(input).paddingLeft).toBe("20px");
});

// DEC-022: the field's box stays put when Reader and Translate appear.
test("the field keeps its box when Reader/Translate appear", async () => {
  const box = (element: Element) => {
    const rect = element.getBoundingClientRect();
    return [rect.x, rect.y, rect.width, rect.height];
  };
  const { screen: blank, input } = await field({ plainTrailing: true });
  emitNativeEvent("tabChanged", {
    ...tabs.activeTab()!,
    projection_revision: stamp(),
    url: null,
  });
  await expect.poll(() => input.value).toBe("");
  input.blur();
  await expect.poll(() => getComputedStyle(input).paddingLeft).toBe("20px");
  const before = box(blank.container.querySelector(".address-field")!);

  emitNativeEvent("tabChanged", {
    ...tabs.activeTab()!,
    projection_revision: stamp(),
    url: "https://de.wikipedia.org/wiki/Webbrowser",
  });
  await expect.element(blank.getByRole("button", { name: m.translate_title() })).toBeVisible();
  expect(box(blank.container.querySelector(".address-field")!)).toEqual(before);
});

test("address shortcut activates on Space and deactivates on empty Backspace", async () => {
  await preferences.init();
  const { screen, input } = await field();
  await userEvent.fill(input, "yt ");
  await expect.element(screen.getByRole("textbox", { name: "Search YouTube" })).toBeVisible();
  expect(screen.container.querySelector("[data-shortcut='youtube']")).not.toBeNull();
  await userEvent.keyboard("{Backspace}");
  await expect.poll(() => input.value).toBe("");
  expect(screen.container.querySelector("[data-shortcut]")).toBeNull();
});
