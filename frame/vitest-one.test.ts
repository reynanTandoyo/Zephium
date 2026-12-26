import { describe, expect, it } from "vitest";
import { reach } from "./vitest-one.ts";

// Fork (T-1295): what a test file that runs alone gets prepared.
describe("the files a test reaches", () => {
  it("follows aliases, relative paths and components, and leaves packages out", () => {
    const { files } = reach("src/shared/ui/RenderBoundary/tests/RenderBoundary.component.test.ts");
    expect(files).toEqual([
      "src/shared/ui/RenderBoundary/RenderBoundary.svelte",
      "src/shared/ui/RenderBoundary/tests/Harness.svelte",
      "src/shared/ui/RenderBoundary/tests/RenderBoundary.component.test.ts",
      "src/shared/ui/RenderBoundary/tests/Throws.svelte",
    ]);
  });

  it("names the messages and words of every file it reaches, not only of the test", () => {
    const shell = reach("src/app/browser/tests/SidebarLook.component.test.ts");
    expect(shell.files).toContain("src/app/browser/tests/SidebarLook.svelte");
    expect(shell.messages.length).toBeGreaterThan(20);
    expect(shell.names("SidebarLook")).toBe(true);
    expect(shell.names("semanticMediaRuntime")).toBe(false);
  });
});
