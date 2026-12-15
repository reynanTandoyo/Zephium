import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";

const mocks = vi.hoisted(() => ({
  pageTranslateRun: vi.fn(),
  pageTranslateShow: vi.fn(),
  pageTranslateClose: vi.fn(),
  runCommand: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", () => ({ commands: mocks }));
vi.mock("$domain/tabs", () => ({
  tabs: { activeId: () => "t1", activeTab: () => ({ url: "https://a.test/" }) },
}));

import TranslateBar from "../components/TranslateBar.svelte";
import { closeTranslate, translatePage } from "$session/translate.svelte";

beforeEach(async () => {
  vi.clearAllMocks();
  mocks.pageTranslateClose.mockResolvedValue(true);
  mocks.runCommand.mockResolvedValue({});
  await closeTranslate("t1");
  vi.clearAllMocks();
});

test("shows nothing until a pass starts", async () => {
  const screen = await render(TranslateBar);
  expect(screen.container.querySelector("[data-translate-bar]")).toBeNull();
});

test("translated bar names the source language and offers Show original and Close", async () => {
  mocks.pageTranslateRun.mockResolvedValue({
    tab: "t1",
    outcome: "translated",
    source_lang: "de",
    target_lang: "en",
    segments: 3,
    partial: false,
  });
  mocks.pageTranslateShow.mockResolvedValue(true);
  const screen = await render(TranslateBar);
  await translatePage("t1", "en", "https://a.test/");
  await expect.element(screen.getByText("Translated from German")).toBeVisible();

  await screen.getByRole("button", { name: "Show original" }).click();
  expect(mocks.pageTranslateShow).toHaveBeenCalledWith("t1", false);
  await expect.element(screen.getByText("Showing the original")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Show translation" })).toBeVisible();

  await screen.getByRole("button", { name: "Close" }).click();
  expect(mocks.pageTranslateClose).toHaveBeenCalledWith("t1");
  expect(screen.container.querySelector("[data-translate-bar]")).toBeNull();
});

test("a missing model shows a notice linking to the AI settings", async () => {
  mocks.pageTranslateRun.mockResolvedValue({
    tab: "t1",
    outcome: "no_model",
    source_lang: null,
    target_lang: "en",
    segments: 0,
    partial: false,
  });
  const screen = await render(TranslateBar);
  await translatePage("t1", "en", "https://a.test/");
  await expect
    .element(screen.getByText("Zephium needs a model. Pick one, or add a key."))
    .toBeVisible();
  await screen.getByRole("button", { name: "Open models" }).click();
  expect(mocks.runCommand).toHaveBeenCalledWith("settings.ai");
});

test("a partial translation says so", async () => {
  mocks.pageTranslateRun.mockResolvedValue({
    tab: "t1",
    outcome: "translated",
    source_lang: null,
    target_lang: "en",
    segments: 3,
    partial: true,
  });
  const screen = await render(TranslateBar);
  await translatePage("t1", "en", "https://a.test/");
  await expect.element(screen.getByText("Translated to English")).toBeVisible();
  await expect.element(screen.getByText("Some text could not be translated.")).toBeVisible();
});

const sameLanguage = {
  tab: "t1",
  outcome: "same_language",
  source_lang: "en",
  target_lang: "en",
  segments: 0,
  partial: false,
};

test("the same-language notice offers the target language, and choosing one translates to it", async () => {
  mocks.pageTranslateRun.mockResolvedValueOnce(sameLanguage);
  const screen = await render(TranslateBar);
  await translatePage("t1", "en", "https://a.test/");
  await expect.element(screen.getByText("This page is already in English.")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Close" })).toBeVisible();

  mocks.pageTranslateRun.mockResolvedValueOnce({
    tab: "t1",
    outcome: "translated",
    source_lang: "en",
    target_lang: "de",
    segments: 3,
    partial: false,
  });
  await screen.getByRole("button", { name: "Translate to", exact: true }).click();
  await screen.getByRole("option", { name: "German" }).click();
  expect(mocks.pageTranslateRun).toHaveBeenLastCalledWith("t1", "de");
  await expect.element(screen.getByText("Translated from English")).toBeVisible();
});

test("a notice no other language can resolve has no language select", async () => {
  mocks.pageTranslateRun.mockResolvedValueOnce({
    ...sameLanguage,
    outcome: "nothing_to_translate",
  });
  const screen = await render(TranslateBar);
  await translatePage("t1", "en", "https://a.test/");
  await expect.element(screen.getByRole("button", { name: "Close" })).toBeVisible();
  expect(screen.container.querySelector(".language")).toBeNull();
});
