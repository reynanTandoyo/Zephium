import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import type { PageAssistAttachmentV1 } from "$shared/ipc/bindings";
import PersonMessage from "../components/PersonMessage.svelte";
import type { Person } from "../lib/conversation";
import { setTabs } from "./tabs-stub.svelte";

// A sent message that carried mail shows one chip naming how much mail, never
// a subject, sender or body: the stored attachment holds only scope and count.

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

const person = (attachments: PageAssistAttachmentV1[], text = "Summarize"): Person => ({
  kind: "person",
  id: 1,
  text,
  suggestion: null,
  attachments,
});

let stage: HTMLElement;

beforeEach(async () => {
  await page.viewport(420, 500);
  setTabs({ tabs: [], active: null, space: "space-1" });
  stage = document.createElement("div");
  stage.style.cssText =
    "position:absolute;inset-block-start:20px;inset-inline-start:20px;inline-size:300px";
  document.body.append(stage);
});

afterEach(async () => {
  stage.remove();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

test("each mail scope shows its own chip with the mail icon", async () => {
  for (const [scope, count, words] of [
    ["message", 1, "This email"],
    ["thread", 6, "This conversation"],
    ["selection", 12, "Emails: 12"],
  ] as const) {
    const screen = await render(PersonMessage, {
      target: stage,
      props: { message: person([{ kind: "mail", scope, count }]) },
    });
    const chip = screen.getByRole("listitem");
    await expect.element(chip).toHaveTextContent(words);
    await expect.element(chip).toHaveAttribute("title", words);
    expect(chip.element().querySelector("svg"), scope).not.toBeNull();
    await screen.unmount();
  }
});

test("German and Russian, dark and light: the chip stays inside the panel and the bubble below it", async () => {
  const colours: Record<string, string> = {};
  for (const locale of ["de", "ru"]) {
    for (const look of ["dark", "light"]) {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = look;
      const tag = `${locale}/${look}`;
      const screen = await render(PersonMessage, {
        target: stage,
        props: {
          message: person(
            [
              { kind: "mail", scope: "thread", count: 4 },
              { kind: "mail", scope: "selection", count: 50 },
            ],
            "Fasse diese sehr lange Unterhaltung mit allen Antworten kurz zusammen",
          ),
        },
      });
      const chips = [...stage.querySelectorAll<HTMLElement>(".chip")];
      expect(
        chips.map((chip) => chip.textContent?.trim()),
        tag,
      ).toEqual([m.assist_attached_mail_thread(), m.assist_attached_mail_selection({ count: 50 })]);
      const box = rect(stage);
      const bubble = rect(stage.querySelector(".bubble")!);
      for (const chip of chips) {
        const c = rect(chip);
        expect(c.x, tag).toBeGreaterThanOrEqual(box.x);
        expect(c.x + c.width, tag).toBeLessThanOrEqual(box.x + box.width);
        expect(c.y + c.height, tag).toBeLessThanOrEqual(bubble.y);
        expect(chip.scrollWidth, tag).toBeLessThanOrEqual(chip.clientWidth + 1);
      }
      colours[tag] = getComputedStyle(chips[0]!).color;
      await screen.unmount();
    }
  }
  expect(colours["de/dark"]).not.toBe(colours["de/light"]);
  expect(colours["ru/dark"]).not.toBe(colours["ru/light"]);
});
