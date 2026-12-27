import "$styles/global.css";
import { afterEach, test, vi } from "vitest";
import { holdsAtEverySize, resetLook } from "./scale-page";

vi.mock("$shared/ipc/bindings", async () => (await import("./scale-native")).nativeBindings());

afterEach(resetLook);

test("every Settings page holds at every interface size, in the widest font", async () => {
  await holdsAtEverySize("en", "lexend", false, ["12", "18"]);
}, 900000);
