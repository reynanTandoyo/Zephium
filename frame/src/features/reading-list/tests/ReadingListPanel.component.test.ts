import { describe, expect, it, vi, beforeEach } from "vitest";
import { render } from "vitest-browser-svelte";
import { commands } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import ReadingListPanel from "../components/ReadingListPanel.svelte";

describe("ReadingListPanel", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("filters unread/all, opens and marks read on click, and removes items", async () => {
    const openSpy = vi.spyOn(commands, "browserOpenUrl").mockResolvedValue("applied" as never);
    const listSpy = vi
      .spyOn(commands, "readingListCall")
      .mockImplementation(async (_profile, call) => {
        if (call.kind === "list") {
          return {
            kind: "list",
            items: [
              {
                id: "1",
                url: "https://example.com/unread",
                title: "Unread Article",
                added_at: String(Date.now() - 60_000),
                read_at: null,
                icon: null,
              },
              {
                id: "2",
                url: "https://example.com/read",
                title: "Read Article",
                added_at: String(Date.now() - 3_600_000),
                read_at: String(Date.now() - 1_800_000),
                icon: null,
              },
            ],
          };
        }
        if (call.kind === "mark_read") return { kind: "marked" };
        if (call.kind === "remove") return { kind: "removed" };
        return { kind: "error", error: "invalid" };
      });

    const screen = await render(ReadingListPanel, { profile: "1" });
    await expect.element(screen.getByText("Unread Article", { exact: true })).toBeVisible();
    await expect.element(screen.getByText("Read Article", { exact: true })).not.toBeInTheDocument();

    await screen.getByText("Unread Article", { exact: true }).click();
    expect(openSpy).toHaveBeenCalledWith("https://example.com/unread", true);
    expect(listSpy).toHaveBeenCalledWith("1", { kind: "mark_read", id: "1", read: true });

    await screen.getByRole("tab", { name: /^all$/i }).click();
    await expect.element(screen.getByText("Read Article", { exact: true })).toBeVisible();
    await expect.element(screen.getByText("Unread Article", { exact: true })).toBeVisible();

    const removeBtn = screen.getByRole("button", { name: /remove/i }).first();
    await removeBtn.click();
    expect(listSpy).toHaveBeenCalledWith("1", { kind: "remove", id: "1" });
  });

  it("reads the open list again when the AI changed it", async () => {
    const item = (id: string, title: string) => ({
      id,
      url: `https://example.com/${id}`,
      title,
      added_at: String(Date.now()),
      read_at: null,
      icon: null,
    });
    const list = vi
      .spyOn(commands, "readingListCall")
      .mockResolvedValue({ kind: "list", items: [item("1", "First")] });
    const screen = await render(ReadingListPanel, { profile: "1" });
    await expect.element(screen.getByText("First", { exact: true })).toBeVisible();

    list.mockResolvedValue({ kind: "list", items: [item("2", "Second"), item("1", "First")] });
    const before = list.mock.calls.length;
    emitNativeEvent("savedChanged", { list: "bookmarks" });
    expect(list).toHaveBeenCalledTimes(before);
    emitNativeEvent("savedChanged", { list: "reading_list" });
    await expect.element(screen.getByText("Second", { exact: true })).toBeVisible();
  });
});
