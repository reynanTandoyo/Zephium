import "$styles/global.css";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { emitNativeEvent } from "$shared/testing/native-events";
import { uiCommands } from "$domain/ui-commands";

const native = vi.hoisted(() => ({
  tabDocument: vi.fn(),
  readChunk: vi.fn(),
  close: vi.fn(async () => true),
  save: vi.fn(async () => ({ status: "ok" as const, data: true })),
  saveAs: vi.fn(async () => ({ status: "ok" as const, data: true })),
  openFile: vi.fn(async () => ({ status: "ok" as const, data: false })),
  openUrl: vi.fn(async () => ({ kind: "accepted" })),
  print: vi.fn(async () => true),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pdfTabDocument: native.tabDocument,
    pdfReadChunk: native.readChunk,
    pdfClose: native.close,
    pdfSave: native.save,
    pdfSaveAs: native.saveAs,
    pdfOpenFile: native.openFile,
    browserOpenUrl: native.openUrl as never,
    framePrint: native.print,
  });
});

/** A three-page PDF: "Zephium" twice in its text, one web link and one
 *  script link that must never become clickable. */
async function samplePdf(): Promise<Uint8Array> {
  const { PDFDocument, PDFName, PDFString, StandardFonts } = await import("pdf-lib");
  const doc = await PDFDocument.create();
  const font = await doc.embedFont(StandardFonts.Helvetica);
  const lines = ["Hello Zephium reader", "A second page", "Zephium again on three"];
  for (const line of lines) {
    const sheet = doc.addPage([300, 400]);
    sheet.drawText(line, { x: 40, y: 340, size: 14, font });
  }
  const link = (uri: string, y: number) =>
    doc.context.register(
      doc.context.obj({
        Type: "Annot",
        Subtype: "Link",
        Rect: [40, y, 200, y + 20],
        Border: [0, 0, 0],
        A: { Type: "Action", S: "URI", URI: PDFString.of(uri) },
      }),
    );
  doc
    .getPage(0)
    .node.set(
      PDFName.of("Annots"),
      doc.context.obj([link("https://example.com/", 100), link("javascript:alert(1)", 40)]),
    );
  return doc.save();
}

function serve(bytes: Uint8Array, name = "sample.pdf") {
  native.tabDocument.mockResolvedValue({
    document_id: "doc-1",
    filename: name,
    byte_len: bytes.length,
    can_save_in_place: false,
    private: false,
  });
  native.readChunk.mockImplementation(async (_id: string, offset: number, len: number) => {
    const part = bytes.subarray(offset, offset + len);
    let text = "";
    for (const byte of part) text += String.fromCharCode(byte);
    return {
      document_id: "doc-1",
      offset,
      total_bytes: bytes.length,
      base64: btoa(text),
      done: offset + part.length >= bytes.length,
    };
  });
}

let host: HTMLElement;

/** The reader fills the pane it stands in, as in the window. */
async function mount() {
  const { default: PdfViewer } = await import("../components/PdfViewer.svelte");
  return render(PdfViewer, { target: host, props: { tab: "tab-1", serial: 1 } });
}

async function openReader() {
  const screen = await mount();
  await expect.element(page.getByRole("group", { name: "Page 3" })).toBeInTheDocument();
  return screen;
}

// pdf.js, its worker and pdf-lib load once, before the first test's clock.
beforeAll(async () => {
  await Promise.all([
    import("pdf-lib"),
    import("pdfjs-dist"),
    import("../components/PdfViewer.svelte"),
  ]);
}, 120_000);

beforeEach(async () => {
  await page.viewport(1000, 700);
  host = document.createElement("div");
  host.style.cssText = "width: 900px; height: 600px; display: flex; flex-direction: column;";
  document.body.append(host);
  await uiCommands.init();
});

afterEach(() => {
  cleanup();
  host.remove();
  uiCommands.dispose();
  vi.clearAllMocks();
  document.querySelector("[data-pdf-print]")?.remove();
});

describe("the PDF reader (T-812)", () => {
  it("opens the tab's PDF from native and gives it back when it closes", async () => {
    serve(await samplePdf());
    const screen = await openReader();
    expect(native.tabDocument).toHaveBeenCalledWith("tab-1");
    await expect.element(page.getByText("sample.pdf")).toBeVisible();
    await expect.element(page.getByText("of 3")).toBeVisible();
    await expect.element(page.getByRole("textbox", { name: "Page number" })).toHaveValue("1");
    await expect
      .poll(() => document.querySelector<HTMLCanvasElement>('[data-page="1"] canvas')?.width ?? 0)
      .toBeGreaterThan(0);
    await screen.unmount();
    expect(native.close).toHaveBeenCalledWith("doc-1");
  });

  it("says so when the tab's PDF is gone, in the same frame", async () => {
    native.tabDocument.mockResolvedValue(null);
    await mount();
    await expect
      .element(page.getByText("This PDF is no longer here. Reload the page to open it again."))
      .toBeVisible();
    await expect.element(page.getByRole("toolbar", { name: "PDF reader" })).toBeVisible();
  });

  it("says so when the bytes are no PDF", async () => {
    serve(new TextEncoder().encode("%PDF-1.7 but nothing else of a PDF"));
    await mount();
    await expect.element(page.getByText("This PDF could not be opened.")).toBeVisible();
  });

  it("zooms without moving its toolbar, and the page list and find box move no page", async () => {
    serve(await samplePdf());
    await openReader();
    const toolbar = page.getByRole("toolbar", { name: "PDF reader" }).element();
    const pages = page.getByRole("document", { name: "Pages" }).element();
    const bar = toolbar.getBoundingClientRect();
    const column = pages.getBoundingClientRect();
    const firstPage = () =>
      page.getByRole("group", { name: "Page 1" }).element().getBoundingClientRect();
    const before = firstPage();

    await page.getByRole("button", { name: "Pages and outline" }).click();
    await expect.element(page.getByRole("tab", { name: "Thumbnails" })).toBeVisible();
    emitNativeEvent("uiCommand", "find.show");
    await expect.element(page.getByRole("searchbox", { name: "Find in PDF" })).toBeVisible();
    expect(firstPage()).toEqual(before);
    expect(pages.getBoundingClientRect()).toEqual(column);

    const zoom = page.getByRole("button", { name: "Actual size" });
    const shown = zoom.element().textContent;
    await page.getByRole("button", { name: "Zoom in", exact: true }).click();
    await expect.element(zoom).not.toHaveTextContent(shown ?? "");
    expect(toolbar.getBoundingClientRect()).toEqual(bar);
    expect(firstPage().width).toBeGreaterThan(before.width);
  });

  it("goes to a typed page and steps between pages", async () => {
    serve(await samplePdf());
    await openReader();
    const box = page.getByRole("textbox", { name: "Page number" });
    await box.fill("3");
    await userEvent.keyboard("{Enter}");
    await expect.element(box).toHaveValue("3");
    await page.getByRole("button", { name: "Previous page" }).click();
    await expect.element(box).toHaveValue("2");
  });

  it("opens a web link through the browser and never a script link", async () => {
    serve(await samplePdf());
    await openReader();
    const link = page.getByRole("button", { name: "https://example.com/" });
    await expect.element(link).toBeInTheDocument();
    expect(document.querySelectorAll('[data-page="1"] .link')).toHaveLength(1);
    await link.click();
    expect(native.openUrl).toHaveBeenCalledWith("https://example.com/", true);
  });

  it("saves through native, which asks where, and saves a copy elsewhere", async () => {
    serve(await samplePdf());
    await openReader();
    await page.getByRole("button", { name: "Save", exact: true }).click();
    expect(native.save).toHaveBeenCalledWith("doc-1");
    await page.getByRole("button", { name: "Save As" }).click();
    expect(native.saveAs).toHaveBeenCalledWith("doc-1");
  });

  it("prints only the PDF's pages", async () => {
    serve(await samplePdf());
    await openReader();
    emitNativeEvent("uiCommand", "pdf.print");
    await expect.poll(() => native.print.mock.calls.length).toBe(1);
    const holder = document.querySelector("[data-pdf-print]");
    expect(holder?.querySelectorAll("img")).toHaveLength(3);
    expect(document.documentElement.dataset.pdfPrinting).toBe("");
    window.dispatchEvent(new Event("afterprint"));
    expect(document.querySelector("[data-pdf-print]")).toBeNull();
    expect(document.documentElement.dataset.pdfPrinting).toBeUndefined();
  });
});

describe("finding in a PDF (T-814)", () => {
  it("counts matches, steps through them and closes on Escape", async () => {
    serve(await samplePdf());
    await openReader();
    emitNativeEvent("uiCommand", "find.show");
    const field = page.getByRole("searchbox", { name: "Find in PDF" });
    await expect.element(field).toHaveFocus();
    await userEvent.keyboard("zephium");
    await expect.element(page.getByText("1 of 2")).toBeVisible();
    await expect.poll(() => document.querySelectorAll(".mark.selected").length).toBeGreaterThan(0);
    // T-819: the marks are a clear highlighter, not a faint theme tint.
    for (const mark of document.querySelectorAll(".mark")) {
      const alpha = Number(
        /\/\s*([\d.]+)|,\s*([\d.]+)\)$/u
          .exec(getComputedStyle(mark).backgroundColor)
          ?.slice(1)
          .find(Boolean),
      );
      expect(alpha).toBeGreaterThanOrEqual(0.5);
    }
    await userEvent.keyboard("{Enter}");
    await expect.element(page.getByText("2 of 2")).toBeVisible();
    emitNativeEvent("uiCommand", "find.next");
    await expect.element(page.getByText("1 of 2")).toBeVisible();
    await page.getByRole("button", { name: "Previous match" }).click();
    await expect.element(page.getByText("2 of 2")).toBeVisible();

    await field.fill("nowhere in it");
    await expect.element(page.getByText("No matches")).toBeVisible();

    await field.click();
    await userEvent.keyboard("{Escape}");
    await expect.element(field).not.toBeInTheDocument();
    expect(document.querySelectorAll(".mark")).toHaveLength(0);
  });
});
