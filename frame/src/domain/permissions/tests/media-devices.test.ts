import { beforeEach, expect, it, vi } from "vitest";
import type { SiteMediaDevicesView } from "$shared/ipc/bindings";

const native = vi.hoisted(() => ({
  get: vi.fn(),
  set: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    siteMediaDevices: native.get,
    siteMediaDeviceSet: native.set,
  });
});

const { deviceNames, get, set } = await import("../media-devices");

const VIEW: SiteMediaDevicesView = {
  supported: true,
  private: false,
  camera: "USB Camera (046d:0825)",
  microphone: null,
  devices: {
    labelled: true,
    cameras: ["Integrated Camera", "USB Camera (046d:0825)"],
    microphones: ["Microphone Array"],
    automatic_camera: "Integrated Camera",
  },
};

beforeEach(() => {
  native.get.mockReset();
  native.set.mockReset();
});

it("reads one site's devices, and null when the desktop refuses or fails", async () => {
  native.get.mockResolvedValueOnce({ status: "ok", data: VIEW });
  expect(await get("https://meet.example")).toEqual(VIEW);
  expect(native.get).toHaveBeenCalledWith("https://meet.example");

  native.get.mockResolvedValueOnce({ status: "error", error: null });
  expect(await get("https://meet.example")).toBeNull();

  native.get.mockRejectedValueOnce(new Error("gone"));
  expect(await get("https://meet.example")).toBeNull();
});

it("a choice is kept only when the desktop says so", async () => {
  native.set.mockResolvedValueOnce({ status: "ok", data: true });
  expect(await set("https://meet.example", "camera", "Integrated Camera")).toBe(true);
  expect(native.set).toHaveBeenCalledWith("https://meet.example", "camera", "Integrated Camera");

  native.set.mockResolvedValueOnce({ status: "ok", data: false });
  expect(await set("https://meet.example", "microphone", null)).toBe(false);
  expect(native.set).toHaveBeenLastCalledWith("https://meet.example", "microphone", null);

  native.set.mockResolvedValueOnce({ status: "error", error: null });
  expect(await set("https://meet.example", "camera", null)).toBe(false);

  native.set.mockRejectedValueOnce(new Error("gone"));
  expect(await set("https://meet.example", "camera", null)).toBe(false);
});

it("a device reads without its USB id, unless the id tells two devices apart", () => {
  const names = deviceNames([
    "HP True Vision FHD Camera (30c9:00c9)",
    "USB Camera (046d:0825)",
    "USB Camera (046d:0826)",
    "Microphone Array (Realtek(R) Audio)",
    "Integrated Camera",
    "Integrated Camera (04f2:b6bf)",
    "(30c9:00c9)",
    "Phone camera (ABCD:12EF)",
    "Camera (30c9:00c9) extra",
  ]);
  expect(names.get("HP True Vision FHD Camera (30c9:00c9)")).toBe("HP True Vision FHD Camera");
  // The same name twice: each keeps the id that tells it apart.
  expect(names.get("USB Camera (046d:0825)")).toBe("USB Camera (046d:0825)");
  expect(names.get("USB Camera (046d:0826)")).toBe("USB Camera (046d:0826)");
  expect(names.get("Integrated Camera")).toBe("Integrated Camera");
  expect(names.get("Integrated Camera (04f2:b6bf)")).toBe("Integrated Camera (04f2:b6bf)");
  // Only a trailing four-by-four hex id is an id; other brackets are the name.
  expect(names.get("Microphone Array (Realtek(R) Audio)")).toBe(
    "Microphone Array (Realtek(R) Audio)",
  );
  expect(names.get("Camera (30c9:00c9) extra")).toBe("Camera (30c9:00c9) extra");
  expect(names.get("Phone camera (ABCD:12EF)")).toBe("Phone camera");
  // A name that is nothing but an id stays as it is.
  expect(names.get("(30c9:00c9)")).toBe("(30c9:00c9)");
  // A label listed twice is one device.
  expect(deviceNames(["USB Camera (046d:0825)", "USB Camera (046d:0825)"])).toEqual(
    new Map([["USB Camera (046d:0825)", "USB Camera"]]),
  );
  expect(deviceNames([])).toEqual(new Map());
});
