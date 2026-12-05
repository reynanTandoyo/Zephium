import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import FolderPrompt from "../components/FolderPrompt.svelte";

// The folder name and confirmation card (T-364): it floats beside its opener,
// moves nothing, keeps Tab inside, and Escape returns focus to the opener.

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x + window.scrollX),
    y: Math.round(y + window.scrollY),
    width: Math.round(width),
    height: Math.round(height),
  };
};

const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

let stage: HTMLElement;
let opener: HTMLButtonElement;
let list: HTMLElement;

beforeEach(async () => {
  await page.viewport(900, 700);
  stage = document.createElement("div");
  stage.style.cssText =
    "position:absolute;inset-block-start:40px;inset-inline-start:40px;inline-size:240px";
  opener = document.createElement("button");
  opener.textContent = "Folder";
  list = document.createElement("ul");
  for (const name of ["Inbox", "Sent", "Projects"]) {
    const row = document.createElement("li");
    row.textContent = name;
    list.append(row);
  }
  stage.append(opener, list);
  document.body.append(stage);
  opener.focus();
});

afterEach(async () => {
  stage.remove();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

function cardOf(container: HTMLElement) {
  return document.querySelector<HTMLElement>(".folder-prompt") ?? container;
}

async function openName(props: Record<string, unknown> = {}) {
  const onsubmit = vi.fn();
  const oncancel = vi.fn();
  const screen = await render(FolderPrompt, {
    props: {
      kind: "name",
      title: m.mail_folder_prompt_new(),
      confirmLabel: m.mail_folder_prompt_create(),
      anchor: opener,
      onsubmit,
      oncancel,
      ...props,
    },
  });
  await frame();
  return { screen, onsubmit, oncancel, card: cardOf(screen.container) };
}

test("a name is trimmed and submitted with Enter, and nothing beside it moves", async () => {
  const before = { opener: rect(opener), list: rect(list), stage: rect(stage) };
  const { onsubmit, card } = await openName();
  // During: the card floats; the opener and the list keep their boxes.
  expect(rect(opener)).toEqual(before.opener);
  expect(rect(list)).toEqual(before.list);
  expect(rect(stage)).toEqual(before.stage);
  expect(getComputedStyle(card).position).toBe("fixed");
  const input = card.querySelector<HTMLInputElement>("input")!;
  expect(document.activeElement).toBe(input);
  // Placed below the opener, inside the window.
  expect(rect(card).y).toBeGreaterThanOrEqual(before.opener.y + before.opener.height);

  await userEvent.keyboard("  Receipts  ");
  await userEvent.keyboard("{Enter}");
  expect(onsubmit).toHaveBeenCalledWith("Receipts");
  expect(rect(list)).toEqual(before.list);
});

test("an empty name cannot be submitted", async () => {
  const { onsubmit, card } = await openName();
  const create = [...card.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) => button.textContent?.trim() === m.mail_folder_prompt_create(),
  )!;
  expect(create.disabled).toBe(true);
  await userEvent.keyboard("   ");
  expect(create.disabled).toBe(true);
  await userEvent.keyboard("{Enter}");
  expect(onsubmit).not.toHaveBeenCalled();
  await userEvent.keyboard("a");
  expect(create.disabled).toBe(false);
});

test("a name stops at 255 characters, typed or given", async () => {
  const { onsubmit, card, screen } = await openName();
  const input = card.querySelector<HTMLInputElement>("input")!;
  await userEvent.keyboard("x".repeat(300));
  expect(input.value).toHaveLength(255);
  await userEvent.keyboard("{Enter}");
  expect(onsubmit).toHaveBeenCalledWith("x".repeat(255));
  await screen.unmount();

  opener.focus();
  const renamed = await openName({
    title: m.mail_folder_prompt_rename(),
    value: "y".repeat(300),
  });
  expect(renamed.card.querySelector<HTMLInputElement>("input")!.value).toHaveLength(255);
});

test("Escape and Cancel close and give focus back to the opener", async () => {
  const first = await openName();
  await userEvent.keyboard("{Escape}");
  expect(first.oncancel).toHaveBeenCalledTimes(1);
  expect(document.activeElement).toBe(opener);
  await first.screen.unmount();

  opener.focus();
  const second = await openName();
  const cancel = [...second.card.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) => button.textContent?.trim() === m.mail_folder_prompt_cancel(),
  )!;
  cancel.click();
  expect(second.oncancel).toHaveBeenCalledTimes(1);
  expect(document.activeElement).toBe(opener);
});

test("a destructive yes starts on Cancel and Tab stays inside the card", async () => {
  const onsubmit = vi.fn();
  const oncancel = vi.fn();
  const question = m.mail_folder_prompt_delete_confirm({
    name: "Projects",
    messages: 12,
    folders: 2,
  });
  await render(FolderPrompt, {
    props: {
      kind: "confirm",
      title: question,
      confirmLabel: m.mail_menu_delete_folder(),
      danger: true,
      anchor: opener,
      onsubmit,
      oncancel,
    },
  });
  await frame();
  const card = document.querySelector<HTMLElement>(".folder-prompt")!;
  expect(card.textContent).toContain(question);
  expect(card.getAttribute("role")).toBe("dialog");
  const [cancel, confirm] = [...card.querySelectorAll<HTMLButtonElement>("button")];
  expect(document.activeElement).toBe(cancel);

  await userEvent.keyboard("{Tab}");
  expect(document.activeElement).toBe(confirm);
  expect(confirm!.matches(":focus-visible")).toBe(true);
  await userEvent.keyboard("{Tab}");
  expect(document.activeElement).toBe(cancel);
  await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
  expect(document.activeElement).toBe(confirm);
  await userEvent.keyboard("{ArrowDown}");
  expect(card.contains(document.activeElement)).toBe(true);
  await userEvent.keyboard("{Enter}");
  expect(onsubmit).toHaveBeenCalledWith("");
  expect(oncancel).not.toHaveBeenCalled();
});

test("a refusal shows in its slot without resizing the card", async () => {
  const { card, screen } = await openName({ value: "Receipts" });
  const before = rect(card);
  await screen.rerender({ error: "The server refused this folder name." });
  await frame();
  expect(card.querySelector('[role="alert"]')!.textContent).toContain("refused");
  expect(rect(card)).toEqual(before);
  await screen.rerender({ error: "" });
  await frame();
  expect(rect(card)).toEqual(before);
});

test("near the bottom edge the card opens above its opener and stays on screen", async () => {
  stage.style.cssText =
    "position:absolute;inset-block-end:8px;inset-inline-end:8px;inline-size:120px";
  const { card } = await openName();
  const box = rect(card);
  const anchor = rect(opener);
  expect(box.y + box.height).toBeLessThanOrEqual(anchor.y);
  expect(box.x + box.width).toBeLessThanOrEqual(window.innerWidth);
  expect(box.x).toBeGreaterThanOrEqual(0);
});

test("German and Russian, dark and light: the text fits inside the card", async () => {
  const colours: Record<string, string> = {};
  for (const locale of ["de", "ru"]) {
    for (const look of ["dark", "light"]) {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = look;
      const tag = `${locale}/${look}`;
      opener.focus();
      const question = m.mail_folder_prompt_empty_confirm({
        name: "Papierkorb mit einem sehr langen Ordnernamen",
        count: 1234,
      });
      const screen = await render(FolderPrompt, {
        props: {
          kind: "confirm",
          title: question,
          confirmLabel: m.mail_menu_empty_trash(),
          danger: true,
          anchor: opener,
          onsubmit: vi.fn(),
          oncancel: vi.fn(),
        },
      });
      await frame();
      const card = document.querySelector<HTMLElement>(".folder-prompt")!;
      const box = rect(card);
      expect(box.x + box.width, tag).toBeLessThanOrEqual(window.innerWidth);
      expect(card.scrollWidth, tag).toBeLessThanOrEqual(card.clientWidth + 1);
      for (const button of card.querySelectorAll("button")) {
        const b = rect(button);
        expect(b.x, tag).toBeGreaterThanOrEqual(box.x);
        expect(b.x + b.width, tag).toBeLessThanOrEqual(box.x + box.width);
      }
      expect(card.textContent, tag).toContain(m.mail_folder_prompt_cancel());
      colours[tag] = getComputedStyle(card).backgroundColor;
      await screen.unmount();
      screen.container.remove();
    }
  }
  expect(colours["de/dark"]).not.toBe(colours["de/light"]);
  expect(colours["ru/dark"]).not.toBe(colours["ru/light"]);
});
