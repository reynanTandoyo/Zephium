import { defineConfig } from "vite";
import { frameConfig } from "./vite.frame.ts";

// Onboarding and the mail window (T-714) have their own builds,
// vite.onboarding.config.ts and vite.mail-window.config.ts, so neither moves
// the browser's chunks; the dev server serves every page from this one.
export default defineConfig(frameConfig(["browser", "panel", "mini"]));
