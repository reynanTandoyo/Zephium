import "$styles/global.css";
import { afterEach, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarV1 } from "$shared/ipc/bindings";
import { formForSlot } from "$domain/calendar";
import EventEditor from "../components/EventEditor.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

afterEach(() => {
  document.body.innerHTML = "";
});

const calendars = [
  { id: "home", account_id: "a", name: "Home", color: "#336699", writable: true },
] as unknown as CalendarV1[];

it("keeps Save and Cancel in view at every height while the fields scroll (T-1198)", async () => {
  await page.viewport(900, 900);
  const host = document.createElement("div");
  host.style.cssText = "inline-size:320px;block-size:360px;overflow-y:auto";
  document.body.append(host);
  await render(EventEditor, {
    target: host,
    props: {
      initial: formForSlot("home", new Date(2026, 5, 10, 9), new Date(2026, 5, 10, 10)),
      editing: false,
      scope: null,
      calendars,
      pending: false,
      fault: null,
      onsave: () => {},
      oncancel: () => {},
    },
  });
  const save = page.getByRole("button", { name: "Save", exact: true });
  await expect.element(save).toBeVisible();
  for (const height of [360, 520, 800]) {
    host.style.blockSize = `${height}px`;
    for (const top of [0, host.scrollHeight]) {
      host.scrollTop = top;
      const foot = save.element().getBoundingClientRect();
      const box = host.getBoundingClientRect();
      expect(foot.top).toBeGreaterThanOrEqual(box.top);
      expect(foot.bottom).toBeLessThanOrEqual(box.bottom + 0.5);
    }
  }
});
