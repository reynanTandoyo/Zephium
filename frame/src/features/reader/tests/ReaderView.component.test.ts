import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { render } from "vitest-browser-svelte";
import ReaderView from "../components/ReaderView.svelte";
import { closeReader, openReader, readerState } from "../lib/reader-state.svelte";

const mocks = vi.hoisted(() => ({
  pageReaderExtract: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", () => ({
  commands: {
    pageReaderExtract: mocks.pageReaderExtract,
  },
}));

describe("ReaderView", () => {
  const speak = vi.fn();
  const pause = vi.fn();
  const resume = vi.fn();
  const cancel = vi.fn();

  beforeEach(() => {
    closeReader();
    mocks.pageReaderExtract.mockReset();
    speak.mockReset();
    pause.mockReset();
    resume.mockReset();
    cancel.mockReset();

    Object.defineProperty(window, "speechSynthesis", {
      configurable: true,
      value: { speak, pause, resume, cancel },
    });
    if (typeof window.SpeechSynthesisUtterance === "undefined") {
      Object.defineProperty(window, "SpeechSynthesisUtterance", {
        configurable: true,
        value: class {
          text: string;
          onend: (() => void) | null = null;
          onerror: (() => void) | null = null;
          constructor(text: string) {
            this.text = text;
          }
        },
      });
    }
  });

  afterEach(() => {
    closeReader();
  });

  it("renders extracted article as plain text (never raw HTML), switches theme, and reads aloud", async () => {
    mocks.pageReaderExtract.mockResolvedValue({
      tab: "tab-42",
      title: "Sample Article",
      site: "example.com",
      url: "https://example.com/posts/sample",
      word_count: 240,
      readable: true,
      blocks: [
        { kind: "heading", level: 2, text: "Section One" },
        { kind: "paragraph", level: 0, text: "<img src=x onerror=alert(1)> Hello reader." },
      ],
    });

    const opened = await openReader("tab-42");
    expect(opened).toBe(true);
    expect(readerState.isOpenFor("tab-42")).toBe(true);

    const screen = await render(ReaderView);

    await expect.element(screen.getByText("Sample Article")).toBeVisible();
    await expect
      .element(screen.getByText("<img src=x onerror=alert(1)> Hello reader."))
      .toBeVisible();
    expect(screen.container.querySelector("img")).toBeNull();

    await screen.getByRole("button", { name: "Sepia" }).click();
    expect(screen.container.querySelector(".reader-root")?.getAttribute("data-theme")).toBe(
      "sepia",
    );

    await screen.getByRole("button", { name: "Read aloud" }).click();
    expect(speak).toHaveBeenCalledTimes(1);

    await screen.getByRole("button", { name: "Pause" }).click();
    expect(pause).toHaveBeenCalledTimes(1);

    await screen.getByRole("button", { name: "Stop" }).click();
    expect(cancel).toHaveBeenCalled();

    await screen.getByRole("button", { name: /Back to page/i }).click();
    expect(readerState.tabId()).toBeNull();
  });
});
