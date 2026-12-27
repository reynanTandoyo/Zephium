import "$styles/global.css";
import { afterEach, test, vi } from "vitest";
import { fonts } from "$domain/appearance";
import { holdsAtEverySize, resetLook } from "./scale-page";

vi.mock("$shared/ipc/bindings", async () => (await import("./scale-native")).nativeBindings());

afterEach(resetLook);

test("every Settings page holds at every interface size, in German read right to left", async () => {
  await holdsAtEverySize("de", "system", true, fonts.FONT_SIZES);
}, 900000);
