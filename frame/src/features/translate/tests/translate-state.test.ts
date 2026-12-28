import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  pageTranslateRun: vi.fn(),
  pageTranslateShow: vi.fn(),
  pageTranslateClose: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", () => ({ commands: mocks }));

import {
  adoptTranslation,
  closeTranslate,
  showTranslated,
  translateActiveTab,
  translatePage,
  translateState,
} from "$session/translate.svelte";

const translated = (extra = {}) => ({
  tab: "t1",
  outcome: "translated",
  source_lang: "de",
  target_lang: "en",
  segments: 12,
  partial: false,
  ...extra,
});

beforeEach(async () => {
  vi.clearAllMocks();
  await closeTranslate("t1");
  await closeTranslate("t2");
  vi.clearAllMocks();
});

describe("translate state", () => {
  it("shows a working bar, then the translation with its source language", async () => {
    let finish!: (value: unknown) => void;
    mocks.pageTranslateRun.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const pending = translatePage("t1", "en", "https://a.test/");
    expect(translateState.view("t1")).toMatchObject({ phase: "working", target: "en" });
    finish(translated());
    expect(await pending).toBe("translated");
    expect(translateState.view("t1")).toMatchObject({
      phase: "translated",
      source: "de",
      partial: false,
    });
    expect(mocks.pageTranslateRun).toHaveBeenCalledWith("t1", "en");
  });

  it("keeps a refused pass as a notice and never calls close for it", async () => {
    mocks.pageTranslateRun.mockResolvedValue(translated({ outcome: "no_model" }));
    expect(await translatePage("t1", "en")).toBe("no_model");
    expect(translateState.view("t1")).toMatchObject({ phase: "notice", outcome: "no_model" });
    await closeTranslate("t1");
    expect(translateState.view("t1")).toBeNull();
    expect(mocks.pageTranslateClose).not.toHaveBeenCalled();
  });

  it("turns a rejected command into a failed notice", async () => {
    mocks.pageTranslateRun.mockRejectedValue(new Error("ipc"));
    expect(await translatePage("t1", "en")).toBe("failed");
    expect(translateState.view("t1")).toMatchObject({ phase: "notice", outcome: "failed" });
  });

  it("drops the answer of a pass whose bar was closed meanwhile", async () => {
    let finish!: (value: unknown) => void;
    mocks.pageTranslateRun.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    mocks.pageTranslateClose.mockResolvedValue(true);
    const pending = translatePage("t1", "en");
    await closeTranslate("t1");
    // Closing a running pass reaches the backend, which stops and restores it.
    expect(mocks.pageTranslateClose).toHaveBeenCalledWith("t1");
    finish(translated());
    expect(await pending).toBeNull();
    expect(translateState.view("t1")).toBeNull();
  });

  it("lets a running pass finish instead of starting a second one", async () => {
    let finish!: (value: unknown) => void;
    mocks.pageTranslateRun.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const pending = translatePage("t1", "en", "https://a.test/");
    expect(await translateActiveTab("t1", "https://a.test/")).toBeNull();
    expect(mocks.pageTranslateRun).toHaveBeenCalledTimes(1);
    finish(translated());
    expect(await pending).toBe("translated");
    expect(translateState.view("t1")).toMatchObject({ phase: "translated", source: "de" });
  });

  it("switches to the original and back, and restores on close", async () => {
    mocks.pageTranslateRun.mockResolvedValue(translated());
    mocks.pageTranslateShow.mockResolvedValue(true);
    mocks.pageTranslateClose.mockResolvedValue(true);
    await translatePage("t1", "en");
    await showTranslated("t1", false);
    expect(mocks.pageTranslateShow).toHaveBeenLastCalledWith("t1", false);
    expect(translateState.view("t1")?.phase).toBe("original");
    await showTranslated("t1", true);
    expect(translateState.view("t1")?.phase).toBe("translated");
    await closeTranslate("t1");
    expect(mocks.pageTranslateClose).toHaveBeenCalledTimes(1);
    expect(translateState.view("t1")).toBeNull();
    // Closing twice is harmless and does not call the backend again.
    await closeTranslate("t1");
    expect(mocks.pageTranslateClose).toHaveBeenCalledTimes(1);
  });

  it("ends the bar when the page no longer holds the translation", async () => {
    mocks.pageTranslateRun.mockResolvedValue(translated());
    mocks.pageTranslateShow.mockResolvedValue(false);
    await translatePage("t1", "en");
    await showTranslated("t1", false);
    expect(translateState.view("t1")).toBeNull();
  });

  it("translates into the language last chosen", async () => {
    mocks.pageTranslateRun.mockResolvedValue(translated());
    await translatePage("t1", "fr");
    await translateActiveTab("t2");
    expect(mocks.pageTranslateRun).toHaveBeenLastCalledWith("t2", "fr");
  });

  it("shows the bar for a page the AI translated, without a model call", async () => {
    mocks.pageTranslateShow.mockResolvedValue(true);
    adoptTranslation("t1", { target: "en", source: "de", partial: true }, "https://a.test/");
    expect(translateState.view("t1")).toEqual({
      phase: "translated",
      target: "en",
      source: "de",
      partial: true,
      url: "https://a.test/",
    });
    await showTranslated("t1", false);
    expect(translateState.view("t1")?.phase).toBe("original");
    expect(mocks.pageTranslateRun).not.toHaveBeenCalled();
  });

  it("does not replace a pass that is still working", async () => {
    let finish!: (value: unknown) => void;
    mocks.pageTranslateRun.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const pending = translatePage("t1", "fr", "https://a.test/");
    adoptTranslation("t1", { target: "en", source: "de", partial: false }, "https://a.test/");
    expect(translateState.view("t1")).toMatchObject({ phase: "working", target: "fr" });
    finish(translated());
    expect(await pending).toBe("translated");
    expect(translateState.view("t1")).toMatchObject({ phase: "translated", target: "fr" });
  });

  it("ignores a missing tab", async () => {
    expect(await translatePage(null, "en")).toBeNull();
    expect(mocks.pageTranslateRun).not.toHaveBeenCalled();
  });
});
