import { describe, expect, it } from "vitest";
import { render } from "vitest-browser-svelte";
import { loadPdfViewer } from "../index";

describe("PdfViewer", () => {
  it("toggles per-PDF paper mode locally without mutating document theme", async () => {
    const { default: PdfViewer } = await loadPdfViewer();
    const beforeTheme = document.documentElement.getAttribute("data-theme");
    const screen = await render(PdfViewer, {
      props: {
        documentId: "test-doc-1",
        filename: "demo.pdf",
        isPrivate: true,
      },
    });

    const paperButton = screen.getByRole("button", { name: "Light paper" });
    await expect.element(paperButton).toHaveAttribute("aria-pressed", "false");
    await paperButton.click();

    await expect
      .element(screen.getByRole("button", { name: "Dark paper" }))
      .toHaveAttribute("aria-pressed", "true");
    expect(document.documentElement.getAttribute("data-theme")).toBe(beforeTheme);

    await expect.element(screen.getByRole("button", { name: "Save", exact: true })).toBeVisible();
    await expect.element(screen.getByRole("button", { name: "Save As" })).toBeVisible();
    await expect.element(screen.getByRole("button", { name: "Print" })).toBeVisible();
  });
});
