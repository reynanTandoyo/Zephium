import { defineConfig } from "vite";
import { frameConfig } from "./vite.frame.ts";

// The float window (T-1114) is built on its own, like the mail window, so the
// small card it draws never shares a graph with the browser's startup.
export default defineConfig(frameConfig(["float"]));
