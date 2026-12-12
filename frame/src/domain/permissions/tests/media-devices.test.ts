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

const { get, set } = await import("../media-devices");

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
