import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import type { MediaDeviceListView, SiteMediaDevicesView } from "$shared/ipc/bindings";
import SiteMediaDevices from "../components/SiteMediaDevices.svelte";

const native = vi.hoisted(() => ({
  get: vi.fn<(origin: string) => Promise<SiteMediaDevicesView | null>>(),
  set: vi.fn<(origin: string, kind: string, label: string | null) => Promise<boolean>>(),
}));
vi.mock("$domain/permissions", () => ({
  mediaDevices: { get: native.get, set: native.set },
}));

const ORIGIN = "https://meet.example";
const BUILT_IN = "Integrated Camera";
const USB = "USB Camera (046d:0825)";

const LISTED: MediaDeviceListView = {
  labelled: true,
  cameras: ["Windows Virtual Camera", BUILT_IN, USB],
  microphones: ["Microphone Array", "Headset Microphone"],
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

beforeEach(() => {
  native.get.mockResolvedValue(view());
  native.set.mockResolvedValue(true);
});
afterEach(() => {
  vi.clearAllMocks();
  document.body.innerHTML = "";
});

function chooser(open = true) {
  return render(SiteMediaDevices, { origin: ORIGIN, open });
}

function optionTexts(select: Element): string[] {
  return [...(select as HTMLSelectElement).options].map((option) => option.text);
}

test("closed, it reads nothing; opening reads once", async () => {
  const screen = await chooser(false);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(native.get).not.toHaveBeenCalled();
  await screen.rerender({ origin: ORIGIN, open: true });
  await expect.element(screen.getByRole("combobox", { name: "Camera" })).toBeVisible();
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

test("the automatic camera is named, and every device the page can use is listed", async () => {
  const screen = await chooser();
  const camera = screen.getByRole("combobox", { name: "Camera" });
  await expect.element(camera).toHaveValue("");
  expect(optionTexts(camera.element())).toEqual([
    m.site_device_automatic_named({ device: BUILT_IN }),
    "Windows Virtual Camera",
    BUILT_IN,
    USB,
  ]);
  const microphone = screen.getByRole("combobox", { name: "Microphone" });
  expect(optionTexts(microphone.element())).toEqual([
    m.site_device_automatic(),
    "Microphone Array",
    "Headset Microphone",
  ]);
  // Everything is named: no note.
  expect(screen.container.querySelector(".note")?.textContent).toBe("");
});

test("a camera and a microphone are chosen for the site and read back", async () => {
  const screen = await chooser();
  const camera = screen.getByRole("combobox", { name: "Camera" });
  native.get.mockResolvedValue(view({ camera: USB }));
  await camera.selectOptions(USB);
  await expect.poll(() => native.set.mock.calls.length).toBe(1);
  expect(native.set).toHaveBeenCalledWith(ORIGIN, "camera", USB);
  await expect.poll(() => native.get.mock.calls.length).toBe(2);
  await expect.element(camera).toHaveValue(USB);

  const microphone = screen.getByRole("combobox", { name: "Microphone" });
  native.get.mockResolvedValue(view({ camera: USB, microphone: "Headset Microphone" }));
  await microphone.selectOptions("Headset Microphone");
  await expect.poll(() => native.set.mock.calls.length).toBe(2);
  expect(native.set).toHaveBeenLastCalledWith(ORIGIN, "microphone", "Headset Microphone");
  await expect.element(microphone).toHaveValue("Headset Microphone");
});

test("Automatic forgets the choice", async () => {
  native.get.mockResolvedValue(view({ camera: USB }));
  const screen = await chooser();
  const camera = screen.getByRole("combobox", { name: "Camera" });
  await expect.element(camera).toHaveValue(USB);
  native.get.mockResolvedValue(view());
  await camera.selectOptions("");
  await expect.poll(() => native.set.mock.calls.length).toBe(1);
  expect(native.set).toHaveBeenCalledWith(ORIGIN, "camera", null);
  await expect.element(camera).toHaveValue("");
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
  const camera = screen.getByRole("combobox", { name: "Camera" });
  // The saved choice stays shown and can be undone.
  await expect.element(camera).toHaveValue(USB);
  expect(optionTexts(camera.element())).toEqual([m.site_device_automatic(), USB]);
  expect(optionTexts(screen.getByRole("combobox", { name: "Microphone" }).element())).toEqual([
    m.site_device_automatic(),
  ]);
});

test("with no page of the site in front, the saved choice shows and the note says why", async () => {
  native.get.mockResolvedValue(view({ microphone: "Headset Microphone", devices: null }));
  const screen = await chooser();
  await expect.element(screen.getByText(m.site_device_no_page())).toBeVisible();
  await expect
    .element(screen.getByRole("combobox", { name: "Microphone" }))
    .toHaveValue("Headset Microphone");
});

test("a choice that was not kept says so and puts the control back", async () => {
  native.set.mockResolvedValue(false);
  const screen = await chooser();
  const camera = screen.getByRole("combobox", { name: "Camera" });
  await expect.element(camera).toHaveValue("");
  await camera.selectOptions(USB);
  await expect.element(screen.getByRole("alert")).toHaveTextContent(m.site_device_failed());
  await expect.element(camera).toHaveValue("");
});

test("a note that comes or goes does not change the section's height", async () => {
  const screen = await chooser();
  await expect.element(screen.getByRole("combobox", { name: "Camera" })).toBeVisible();
  const section = screen.container.querySelector("section")!;
  const without = section.getBoundingClientRect().height;

  native.get.mockResolvedValue(view({ devices: null }));
  await screen.rerender({ origin: ORIGIN, open: false });
  await screen.rerender({ origin: ORIGIN, open: true });
  await expect.element(screen.getByText(m.site_device_no_page())).toBeVisible();
  expect(screen.container.querySelector("section")!.getBoundingClientRect().height).toBe(without);
});
