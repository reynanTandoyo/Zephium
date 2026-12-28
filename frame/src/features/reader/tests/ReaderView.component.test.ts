import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { render } from "vitest-browser-svelte";
import ReaderView from "../components/ReaderView.svelte";
import {
  closeReader,
  openReader,
  readerState,
  requestReadAloud,
  requestStopReading,
} from "$session/reader.svelte";

const mocks = vi.hoisted(() => ({
  pageReaderExtract: vi.fn(),
  pageReaderCover: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", () => ({
  commands: {
    pageReaderExtract: mocks.pageReaderExtract,
    pageReaderCover: mocks.pageReaderCover,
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
    mocks.pageReaderCover.mockReset();
    mocks.pageReaderCover.mockResolvedValue({ status: "admitted" });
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

  it("shows the article's pictures at their place, with their words", async () => {
    const dot =
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jD1sAAAAASUVORK5CYII=";
    const block = (text: string) => ({
      kind: "paragraph",
      level: 0,
      text,
      runs: [{ text, href: null }],
    });
    const picture = (after: number, alt: string, caption: string) => ({
      after,
      data_url: dot,
      alt,
      caption,
      width: 1,
      height: 1,
    });
    mocks.pageReaderExtract.mockResolvedValue({
      tab: "tab-7",
      title: "Cats",
      site: null,
      url: null,
      word_count: 80,
      readable: true,
      blocks: [block("First"), block("Second")],
      pictures: [picture(1, "A cat", "The <b>cat</b>"), picture(9, "Its tail", "")],
    });
    await openReader("tab-7");
    render(ReaderView);
    await vi.waitFor(() => expect(document.querySelector(".body img")).not.toBeNull());
    const order = [...document.querySelectorAll(".body > *")].map(
      (item) => item.querySelector("img")?.alt ?? item.textContent,
    );
    expect(order).toEqual(["First", "A cat", "Second", "Its tail"]);
    expect(document.querySelector("figcaption")?.textContent).toBe("The <b>cat</b>");
    expect(document.querySelectorAll("figcaption")).toHaveLength(1);
  });

  it("reads aloud, pauses and stops by command, opening the reader first", async () => {
    mocks.pageReaderExtract.mockResolvedValue({
      tab: "tab-5",
      title: "Spoken",
      site: null,
      url: null,
      word_count: 2,
      readable: true,
      blocks: [{ kind: "paragraph", level: 0, text: "Hello", runs: [] }],
      pictures: [],
    });
    requestReadAloud("tab-5");
    expect(readerState.isOpenFor("tab-5")).toBe(true);
    render(ReaderView);
    await vi.waitFor(() => expect(speak).toHaveBeenCalledTimes(1));

    requestReadAloud("tab-5");
    await vi.waitFor(() => expect(pause).toHaveBeenCalledTimes(1));

    requestReadAloud("tab-5");
    await vi.waitFor(() => expect(resume).toHaveBeenCalledTimes(1));

    cancel.mockClear();
    requestStopReading();
    await vi.waitFor(() => expect(cancel).toHaveBeenCalled());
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
        {
          kind: "heading",
          level: 2,
          text: "Section One",
          runs: [{ text: "Section One", href: null }],
        },
        {
          kind: "paragraph",
          level: 0,
          text: "<img src=x onerror=alert(1)> Hello reader.",
          runs: [{ text: "<img src=x onerror=alert(1)> Hello reader.", href: null }],
        },
        {
          kind: "paragraph",
          level: 0,
          text: "See the engine for more.",
          runs: [
            { text: "See ", href: null },
            { text: "the engine", href: "https://example.com/engine" },
            { text: " for more.", href: null },
          ],
        },
      ],
    });

    const opened = await openReader("tab-42");
    expect(opened).toBe(true);
    expect(readerState.isOpenFor("tab-42")).toBe(true);
    // The page's native view steps aside so the reader is what shows.
    expect(mocks.pageReaderCover).toHaveBeenLastCalledWith("tab-42", true);

    const screen = await render(ReaderView);

    await expect.element(screen.getByText("Sample Article")).toBeVisible();
    await expect
      .element(screen.getByText("<img src=x onerror=alert(1)> Hello reader."))
      .toBeVisible();
    expect(screen.container.querySelector("img")).toBeNull();
    // Links stay in their sentence, and a section title looks like one (T-1199).
    await expect.element(screen.getByText("See the engine for more.")).toBeVisible();
    await expect.element(screen.getByRole("link", { name: "the engine" })).toBeVisible();
    const size = (selector: string) =>
      parseFloat(getComputedStyle(screen.container.querySelector(selector)!).fontSize);
    expect(size(".body h2")).toBeGreaterThan(size(".body p"));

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

describe("Reader cover", () => {
  beforeEach(() => {
    closeReader();
    mocks.pageReaderExtract.mockReset();
    mocks.pageReaderCover.mockReset();
    mocks.pageReaderCover.mockResolvedValue({ status: "admitted" });
    mocks.pageReaderExtract.mockResolvedValue({
      tab: "a",
      title: "",
      site: null,
      url: null,
      word_count: 0,
      readable: false,
      blocks: [],
    });
  });

  it("gives the page back when the reader closes or moves to another tab", async () => {
    await openReader("a");
    await openReader("b");
    expect(mocks.pageReaderCover.mock.calls).toEqual([
      ["a", true],
      ["a", false],
      ["b", true],
    ]);
    closeReader();
    expect(mocks.pageReaderCover).toHaveBeenLastCalledWith("b", false);
  });
});
