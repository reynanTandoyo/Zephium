import { getCurrentWindow } from "@tauri-apps/api/window";
import { mount, flushSync } from "svelte";
import App from "$app/mail-window/MailWindowApp.svelte";

try {
  const label = getCurrentWindow().label;
  if (!/^mailwin-[1-9]\d*$/.test(label)) throw new Error("unexpected native surface");
  const target = document.getElementById("root");
  if (!(target instanceof HTMLElement)) throw new Error("trusted UI root is unavailable");
  mount(App, { target });
  flushSync();
} catch {
  console.error("trusted mail window initialization failed");
}
