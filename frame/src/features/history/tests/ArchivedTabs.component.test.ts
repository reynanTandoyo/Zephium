import { describe, expect, it, vi, beforeEach } from "vitest";
import { render } from "vitest-browser-svelte";
import { commands } from "$shared/ipc/bindings";
import ArchivedTabs from "../components/ArchivedTabs.svelte";

describe("ArchivedTabs", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("lists archived tabs, restores on click, and removes on delete", async () => {
    const archiveSpy = vi
      .spyOn(commands, "archiveCall")
      .mockImplementation(async (_profile, call) => {
        if (call.kind === "list") {
          return {
            kind: "list",
            items: [
              {
                id: "10",
                space: "1",
                url: "https://rust-lang.org/learn",
                title: "Learn Rust",
                archived_at: String(Date.now() - 3_600_000),
                icon: null,
              },
              {
                id: "11",
                space: "1",
                url: "https://svelte.dev/docs",
                title: "Svelte Docs",
                archived_at: String(Date.now() - 86_400_000),
                icon: null,
              },
            ],
          };
        }
        if (call.kind === "restore") return { kind: "restored" };
        if (call.kind === "remove") return { kind: "removed" };
        return { kind: "cleared" };
      });

    const screen = await render(ArchivedTabs, { profile: "1" });
    await expect.element(screen.getByText("Learn Rust")).toBeVisible();
    await expect.element(screen.getByText("Svelte Docs")).toBeVisible();

    await screen.getByText("Learn Rust").click();
    expect(archiveSpy).toHaveBeenCalledWith("1", { kind: "restore", id: "10" });
    await expect.element(screen.getByText("Learn Rust")).not.toBeInTheDocument();

    const removeBtn = screen.getByRole("button", { name: /remove/i }).first();
    await removeBtn.click();
    expect(archiveSpy).toHaveBeenCalledWith("1", { kind: "remove", id: "11" });
    await expect.element(screen.getByText("Svelte Docs")).not.toBeInTheDocument();
  });
});
