import { defineConfig } from "vite";
import { frameConfig } from "./vite.frame.ts";

// A popped-out mail window (T-714) is built on its own, like onboarding, so
// sharing Mail's code with the browser never splits the browser's startup.
export default defineConfig(frameConfig(["mail-window"]));
