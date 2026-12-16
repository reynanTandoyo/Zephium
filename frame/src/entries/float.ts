import { getCurrentWindow } from "@tauri-apps/api/window";
import { mount, flushSync } from "svelte";
import App from "$app/float/FloatApp.svelte";
import "$styles/float.css";

try {
  const label = getCurrentWindow().label;
  if (label !== "float") throw new Error("unexpected native surface");
  const target = document.getElementById("root");
  if (!(target instanceof HTMLElement)) throw new Error("trusted UI root is unavailable");
  mount(App, { target });
  flushSync();
} catch {
  console.error("trusted float window initialization failed");
}
