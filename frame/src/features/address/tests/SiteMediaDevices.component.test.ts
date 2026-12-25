import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import type { MediaDeviceListView, SiteMediaDevicesView } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import SiteMediaDevices from "../components/SiteMediaDevices.svelte";

const native = vi.hoisted(() => ({
  get: vi.fn<(origin: string) => Promise<SiteMediaDevicesView | null>>(),
  set: vi.fn<(origin: string, kind: string, label: string | null) => Promise<boolean>>(),
  permissions: vi.fn<(origin: string) => Promise<unknown>>(),
}));
vi.mock("$domain/permissions", async () => {
  const actual = await vi.importActual<typeof import("$domain/permissions")>("$domain/permissions");
  return {
    mediaDevices: {
      get: native.get,
      set: native.set,
      deviceNames: actual.mediaDevices.deviceNames,
    },
    sitePermissions: { list: native.permissions },
  };
});

const ORIGIN = "https://meet.example";
const BUILT_IN = "HP True Vision FHD Camera (30c9:00c9)";
const USB = "USB Camera (046d:0825)";
const PHONE = "Windows Virtual Camera";

const LISTED: MediaDeviceListView = {
  labelled: true,
  cameras: [PHONE, BUILT_IN, USB],
  microphones: ["Microphone Array (Realtek(R) Audio)", "Headset Microphone"],
  automatic_camera: BUILT_IN,
};

function view(over: Partial<SiteMediaDevicesView> = {}): SiteMediaDevicesView {
  return {
    supported: true,
    private: false,
    camera: null,
    microphone: null,
    devices: LISTED,
    ...over,
  };
}

beforeEach(async () => {
  await page.viewport(800, 700);
  native.get.mockResolvedValue(view());
  native.set.mockResolvedValue(true);
  // The site asked for the camera once, so its devices are worth a choice.
  native.permissions.mockResolvedValue({
    kinds: ["camera", "microphone"],
    entries: [{ origin: ORIGIN, kind: "camera", decision: "allow" }],
    complete: true,
  });
});
afterEach(async () => {
  vi.clearAllMocks();
  document.body.innerHTML = "";
  await applyLanguage("en");
});

/** The chooser inside a panel as the site panel holds it: 230px wide, and
 *  clipping and scrolling what is in it. */
async function chooser(open = true, panel = "inline-size:230px;max-block-size:600px") {
  const screen = await render(SiteMediaDevices, { origin: ORIGIN, open });
  screen.container.style.cssText = `${panel};overflow-y:auto;padding:6px;box-sizing:border-box`;
  return screen;
}

const control = (screen: Awaited<ReturnType<typeof chooser>>, kind: "camera" | "microphone") =>
  screen.container.querySelector<HTMLButtonElement>(
    `.device[data-kind="${kind}"] .device-trigger`,
  )!;
const list = (screen: Awaited<ReturnType<typeof chooser>>, kind: "camera" | "microphone") =>
  screen.container.querySelector<HTMLElement>(`.device[data-kind="${kind}"] .device-list`)!;

/** Each row's name, and the device Automatic picks under it. */
function rowsOf(menu: HTMLElement) {
  return [...menu.querySelectorAll<HTMLElement>('[role="menuitem"]')].map((row) => ({
    name: row.querySelector(".option-name")?.textContent,
    detail: row.querySelector(".option-detail")?.textContent ?? null,
    chosen: row.getAttribute("aria-current") === "true",
  }));
}

async function openList(
  screen: Awaited<ReturnType<typeof chooser>>,
  kind: "camera" | "microphone",
) {
  control(screen, kind).click();
  await expect.poll(() => list(screen, kind).dataset.open).toBe("true");
  // The list grows in from 96%: measure it where it comes to rest, as the
  // person sees it, not part way through the opening.
  await Promise.all(
    list(screen, kind)
      .getAnimations()
      .map((animation) => animation.finished),
  );
  return list(screen, kind);
}

test("closed, it reads nothing; opening reads once", async () => {
  const screen = await chooser(false);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(native.get).not.toHaveBeenCalled();
  await screen.rerender({ origin: ORIGIN, open: true });
  await expect.element(screen.getByRole("button", { name: /^Camera: / })).toBeVisible();
  expect(native.get).toHaveBeenCalledExactlyOnceWith(ORIGIN);
});

test("where the system asks which device to use, or nothing can be read, it draws nothing", async () => {
  native.get.mockResolvedValue(view({ supported: false }));
  const screen = await chooser();
  await expect.poll(() => native.get.mock.calls.length).toBe(1);
  expect(screen.container.querySelector("section")).toBeNull();

  native.get.mockResolvedValue(null);
  await screen.rerender({ origin: ORIGIN, open: false });
  await screen.rerender({ origin: ORIGIN, open: true });
  await expect.poll(() => native.get.mock.calls.length).toBe(2);
  expect(screen.container.querySelector("section")).toBeNull();
});

test("Automatic reads Automatic, with the camera it picks under it, and USB ids are gone", async () => {
  const screen = await chooser();
  const camera = screen.getByRole("button", {
    name: m.site_device_menu({
      kind: "Camera",
      device: m.site_device_automatic_named({ device: "HP True Vision FHD Camera" }),
    }),
  });
  await expect.element(camera).toHaveTextContent(m.site_device_automatic());
  await expect.element(camera).toHaveAttribute("aria-haspopup", "menu");
  expect(rowsOf(await openList(screen, "camera"))).toEqual([
    { name: m.site_device_automatic(), detail: "HP True Vision FHD Camera", chosen: true },
    { name: PHONE, detail: null, chosen: false },
    { name: "HP True Vision FHD Camera", detail: null, chosen: false },
    { name: "USB Camera", detail: null, chosen: false },
  ]);
  await userEvent.keyboard("{Escape}");
  expect(rowsOf(await openList(screen, "microphone"))).toEqual([
    { name: m.site_device_automatic(), detail: null, chosen: true },
    // Brackets that are not a USB id are part of the name.
    { name: "Microphone Array (Realtek(R) Audio)", detail: null, chosen: false },
    { name: "Headset Microphone", detail: null, chosen: false },
  ]);
  // Everything is named: no note, and nothing reads a raw id.
  expect(screen.container.querySelector(".note")?.textContent).toBe("");
  expect(screen.container.textContent).not.toMatch(/\([0-9a-f]{4}:[0-9a-f]{4}\)/iu);
});

test("two devices of the same name keep the ids that tell them apart", async () => {
  native.get.mockResolvedValue(
    view({
      devices: {
        ...LISTED,
        cameras: [BUILT_IN, USB, "USB Camera (046d:0826)"],
      },
    }),
  );
  const screen = await chooser();
  await expect.element(screen.getByRole("button", { name: /^Camera: / })).toBeVisible();
  expect(rowsOf(await openList(screen, "camera")).map((row) => row.name)).toEqual([
    m.site_device_automatic(),
    "HP True Vision FHD Camera",
    USB,
    "USB Camera (046d:0826)",
  ]);
});

test("a camera and a microphone are chosen for the site, by their whole labels, and read back", async () => {
  const screen = await chooser();
  native.get.mockResolvedValue(view({ camera: USB }));
  await openList(screen, "camera");
  await screen.getByRole("menuitem", { name: "USB Camera" }).click();
  await expect.poll(() => native.set.mock.calls.length).toBe(1);
  expect(native.set).toHaveBeenCalledWith(ORIGIN, "camera", USB);
  await expect.poll(() => native.get.mock.calls.length).toBe(2);
  // Choosing closes the list and shows the device on the control.
  await expect.poll(() => list(screen, "camera").dataset.open).toBe("false");
  await expect
    .element(screen.getByRole("button", { name: /^Camera: / }))
    .toHaveTextContent("USB Camera");

  native.get.mockResolvedValue(view({ camera: USB, microphone: "Headset Microphone" }));
  await openList(screen, "microphone");
  await screen.getByRole("menuitem", { name: "Headset Microphone" }).click();
  await expect.poll(() => native.set.mock.calls.length).toBe(2);
  expect(native.set).toHaveBeenLastCalledWith(ORIGIN, "microphone", "Headset Microphone");
  await expect
    .element(screen.getByRole("button", { name: /^Microphone: / }))
    .toHaveTextContent("Headset Microphone");
  expect(rowsOf(await openList(screen, "microphone")).find((row) => row.chosen)?.name).toBe(
    "Headset Microphone",
  );
});

test("Automatic forgets the choice", async () => {
  native.get.mockResolvedValue(view({ camera: USB }));
  const screen = await chooser();
  await expect
    .element(screen.getByRole("button", { name: /^Camera: / }))
    .toHaveTextContent("USB Camera");
  native.get.mockResolvedValue(view());
  await openList(screen, "camera");
  await screen.getByRole("menuitem", { name: /^Automatic/ }).click();
  await expect.poll(() => native.set.mock.calls.length).toBe(1);
  expect(native.set).toHaveBeenCalledWith(ORIGIN, "camera", null);
  await expect
    .element(screen.getByRole("button", { name: /^Camera: / }))
    .toHaveTextContent(m.site_device_automatic());
});

test("picking the device already in use changes nothing", async () => {
  const screen = await chooser();
  await openList(screen, "camera");
  await screen.getByRole("menuitem", { name: /^Automatic/ }).click();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(native.set).not.toHaveBeenCalled();
});

test("before the site may use a device, the page names none and says how to list them", async () => {
  native.get.mockResolvedValue(
    view({
      camera: USB,
      devices: { labelled: false, cameras: [], microphones: [], automatic_camera: null },
    }),
  );
  const screen = await chooser();
  await expect.element(screen.getByText(m.site_device_unlabelled())).toBeVisible();
  // The saved choice stays shown and can be undone.
  await expect
    .element(screen.getByRole("button", { name: /^Camera: / }))
    .toHaveTextContent("USB Camera");
  expect(rowsOf(await openList(screen, "camera"))).toEqual([
    { name: m.site_device_automatic(), detail: null, chosen: false },
    { name: "USB Camera", detail: null, chosen: true },
  ]);
  await userEvent.keyboard("{Escape}");
  expect(rowsOf(await openList(screen, "microphone"))).toEqual([
    { name: m.site_device_automatic(), detail: null, chosen: true },
  ]);
});

test("with no page of the site in front, the saved choice shows and the note says why", async () => {
  native.get.mockResolvedValue(view({ microphone: "Headset Microphone", devices: null }));
  const screen = await chooser();
  await expect.element(screen.getByText(m.site_device_no_page())).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: /^Microphone: / }))
    .toHaveTextContent("Headset Microphone");
});

test("a choice that was not kept says so and puts the control back", async () => {
  native.set.mockResolvedValue(false);
  const screen = await chooser();
  await openList(screen, "camera");
  await screen.getByRole("menuitem", { name: "USB Camera" }).click();
  await expect.element(screen.getByRole("alert")).toHaveTextContent(m.site_device_failed());
  await expect
    .element(screen.getByRole("button", { name: /^Camera: / }))
    .toHaveTextContent(m.site_device_automatic());
});

test("a note that comes or goes does not change the section's height", async () => {
  const screen = await chooser();
  await expect.element(screen.getByRole("button", { name: /^Camera: / })).toBeVisible();
  const section = screen.container.querySelector("section")!;
  const without = section.getBoundingClientRect().height;

  native.get.mockResolvedValue(view({ devices: null }));
  await screen.rerender({ origin: ORIGIN, open: false });
  await screen.rerender({ origin: ORIGIN, open: true });
  await expect.element(screen.getByText(m.site_device_no_page())).toBeVisible();
  expect(screen.container.querySelector("section")!.getBoundingClientRect().height).toBe(without);
});

// Fork (T-795): each name sits over a control as wide as the panel, both on
// one edge, so a device's name has the panel's whole width in every language.
for (const locale of ["en", "de", "ru"]) {
  test(`in ${locale}, the names stack over full-width controls that line up and show a device whole`, async () => {
    await applyLanguage(locale);
    native.get.mockResolvedValue(view({ camera: BUILT_IN, microphone: "Headset Microphone" }));
    const screen = await chooser();
    await expect.poll(() => control(screen, "camera")?.textContent).toContain("HP True Vision");
    const rect = (element: Element) => element.getBoundingClientRect();
    const [camera, microphone] = (["camera", "microphone"] as const).map((kind) => {
      const row = screen.container.querySelector<HTMLElement>(`.device[data-kind="${kind}"]`)!;
      return { row, name: row.querySelector(".name")!, trigger: control(screen, kind) };
    });
    for (const { row, name, trigger } of [camera!, microphone!]) {
      const inner =
        rect(row).width - 2 * Number.parseFloat(getComputedStyle(row).paddingInlineStart);
      expect(Math.abs(rect(trigger).width - inner), locale).toBeLessThan(1);
      expect(rect(name).bottom, locale).toBeLessThanOrEqual(rect(trigger).top + 0.5);
      expect(Math.abs(rect(name).left - rect(trigger).left), locale).toBeLessThan(0.5);
      const value = trigger.querySelector<HTMLElement>(".value")!;
      expect(value.scrollWidth, locale).toBeLessThanOrEqual(value.clientWidth);
    }
    expect(rect(camera!.trigger).left).toBe(rect(microphone!.trigger).left);
    expect(rect(camera!.trigger).width).toBe(rect(microphone!.trigger).width);
    expect(control(screen, "camera").textContent).toContain("HP True Vision FHD Camera");
    expect(control(screen, "camera").textContent).not.toContain("30c9");
  });
}

// DEC-022: the list is laid over the panel, inside its edges; the panel keeps
// its size and does not scroll, open or shut.
test("the list opens over the panel without growing it, scrolling it or leaving it", async () => {
  const screen = await chooser();
  const panel = screen.container;
  await expect.element(screen.getByRole("button", { name: /^Camera: / })).toBeVisible();
  const before = panel.getBoundingClientRect();
  const height = panel.scrollHeight;
  expect(height).toBeLessThanOrEqual(panel.clientHeight);

  const menu = await openList(screen, "camera");
  const after = panel.getBoundingClientRect();
  expect(after.width).toBe(before.width);
  expect(after.height).toBe(before.height);
  expect(panel.scrollHeight).toBe(height);
  const box = menu.getBoundingClientRect();
  const trigger = control(screen, "camera").getBoundingClientRect();
  expect(box.left).toBeGreaterThanOrEqual(after.left);
  expect(box.right).toBeLessThanOrEqual(after.right);
  expect(Math.abs(box.width - trigger.width)).toBeLessThan(1);
  await userEvent.keyboard("{Escape}");
  await expect.poll(() => menu.dataset.open).toBe("false");
  expect(panel.scrollHeight).toBe(height);
});

test("near the panel's foot the list opens over its control, and scrolls inside the panel when longer", async () => {
  const cameras = Array.from({ length: 12 }, (_, at) => `Camera ${at + 1}`);
  native.get.mockResolvedValue(view({ devices: { ...LISTED, cameras } }));
  // A panel with more above the chooser than below it.
  const screen = await chooser(true, "inline-size:230px;block-size:420px");
  screen.container.style.paddingBlockStart = "300px";
  await expect.element(screen.getByRole("button", { name: /^Camera: / })).toBeVisible();
  const panel = screen.container;
  const height = panel.scrollHeight;
  const menu = await openList(screen, "microphone");
  const trigger = control(screen, "microphone").getBoundingClientRect();
  // Up: it ends above the control, and stays inside the panel.
  expect(menu.getBoundingClientRect().bottom).toBeLessThanOrEqual(trigger.top);
  expect(menu.getBoundingClientRect().top).toBeGreaterThanOrEqual(
    panel.getBoundingClientRect().top,
  );
  expect(panel.scrollHeight).toBe(height);
  await userEvent.keyboard("{Escape}");

  // Twelve cameras do not fit: the list scrolls its own rows.
  const cameraMenu = await openList(screen, "camera");
  const rows = cameraMenu.querySelector<HTMLElement>(".options")!;
  expect(rows.scrollHeight).toBeGreaterThan(rows.clientHeight);
  expect(cameraMenu.getBoundingClientRect().top).toBeGreaterThanOrEqual(
    panel.getBoundingClientRect().top,
  );
  expect(panel.scrollHeight).toBe(height);
});

test("from the keyboard: the device in use takes focus, arrows move, Escape returns to the control", async () => {
  native.get.mockResolvedValue(view({ camera: USB }));
  const screen = await chooser();
  await expect
    .element(screen.getByRole("button", { name: /^Camera: / }))
    .toHaveTextContent("USB Camera");
  const trigger = control(screen, "camera");
  trigger.focus();
  await userEvent.keyboard("{ArrowDown}");
  await expect.poll(() => list(screen, "camera").dataset.open).toBe("true");
  await expect.poll(() => document.activeElement?.textContent?.trim()).toBe("USB Camera");
  await userEvent.keyboard("{ArrowUp}");
  expect(document.activeElement?.textContent?.trim()).toBe("HP True Vision FHD Camera");
  await userEvent.keyboard("{Escape}");
  await expect.poll(() => list(screen, "camera").dataset.open).toBe("false");
  expect(document.activeElement).toBe(trigger);
  expect(native.set).not.toHaveBeenCalled();
});

test("a site that never asked for a camera or microphone shows no choice (T-1226)", async () => {
  native.permissions.mockResolvedValue({ kinds: ["camera"], entries: [], complete: true });
  const quiet = await render(SiteMediaDevices, { origin: ORIGIN, open: true });
  await vi.waitFor(() => expect(native.get).toHaveBeenCalled());
  await new Promise((done) => setTimeout(done, 50));
  expect(quiet.container.querySelector('[data-testid="site-devices"]')).toBeNull();
  // One it is using right now, or a device chosen for it, brings the choice back.
  await quiet.rerender({ capture: { camera: "active", microphone: "none" } });
  await expect.poll(() => quiet.container.querySelector(".device")).not.toBeNull();
});
