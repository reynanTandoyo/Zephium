import { describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { PdfTabGroup } from "../index";

describe("PdfTabGroup", () => {
  it("collapses and expands open PDF tabs without horizontal layout shift", async () => {
    const onSelect = vi.fn();
    const onClose = vi.fn();
    const screen = await render(PdfTabGroup, {
      props: {
        tabs: [
          { id: "t1", title: "Spec.pdf", active: true },
          { id: "t2", title: "Invoice.pdf", active: false },
        ],
        onSelect,
        onClose,
      },
    });

    const header = screen.getByRole("button", { name: /PDFs/ });
    await expect.element(header).toHaveAttribute("aria-expanded", "true");
    await expect.element(screen.getByText("Spec.pdf")).toBeVisible();
    await expect.element(screen.getByText("Invoice.pdf")).toBeVisible();

    const beforeRect = (header.element() as HTMLElement).getBoundingClientRect();
    await header.click();
    await expect.element(header).toHaveAttribute("aria-expanded", "false");
    const afterRect = (header.element() as HTMLElement).getBoundingClientRect();
    expect(afterRect.left).toBe(beforeRect.left);
    expect(afterRect.width).toBe(beforeRect.width);

    await header.click();
    await screen.getByRole("button", { name: "Invoice.pdf", exact: true }).click();
    expect(onSelect).toHaveBeenCalledWith("t2");
  });
});
