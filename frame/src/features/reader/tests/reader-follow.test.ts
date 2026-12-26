import { beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  pageReaderExtract: vi.fn(),
  pageReaderCover: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", () => ({ commands: mocks }));

import {
  closeReader,
  followReaderTab,
  openReader,
  readerState,
  toggleReader,
} from "$session/reader.svelte";

beforeEach(() => {
  closeReader();
  vi.clearAllMocks();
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

it("closes when its tab goes to another document, not on a fragment", async () => {
  await openReader("a");
  followReaderTab("a", "https://news.test/story");
  followReaderTab("a", "https://news.test/story#comments");
  expect(readerState.isOpenFor("a")).toBe(true);
  // Another tab in front says nothing about the reader's tab.
  followReaderTab("b", "https://other.test/");
  expect(readerState.isOpenFor("a")).toBe(true);

  followReaderTab("a", "https://news.test/next");
  expect(readerState.isOpenFor("a")).toBe(false);
  expect(mocks.pageReaderCover).toHaveBeenLastCalledWith("a", false);
});

it("learns the document again for each opening", async () => {
  await openReader("a");
  followReaderTab("a", "https://news.test/one");
  await openReader("a");
  followReaderTab("a", "https://news.test/two");
  expect(readerState.isOpenFor("a")).toBe(true);
});

it("the reader's button opens it and goes back to the page", () => {
  toggleReader("a");
  expect(readerState.isOpenFor("a")).toBe(true);
  toggleReader("a");
  expect(readerState.isOpenFor("a")).toBe(false);
  expect(mocks.pageReaderCover).toHaveBeenLastCalledWith("a", false);
  // In another tab it opens there instead of closing the first one's.
  toggleReader("a");
  toggleReader("b");
  expect(readerState.isOpenFor("b")).toBe(true);
  toggleReader(null);
  expect(readerState.isOpenFor("b")).toBe(true);
});
