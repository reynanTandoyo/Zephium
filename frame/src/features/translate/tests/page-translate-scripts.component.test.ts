import { afterEach, expect, inject, test } from "vitest";

declare module "vitest" {
  export interface ProvidedContext {
    pageTranslateScripts: { collect: string; apply: string; show: string; close: string };
  }
}

/**
 * The engine embeds these four programs and fills their placeholders; the
 * test fills them the same way and runs them against a real document, as the
 * engine's `evaluate_script` does.
 */
const scripts = inject("pageTranslateScripts");
let frame: HTMLIFrameElement | null = null;

afterEach(() => {
  frame?.remove();
  frame = null;
});

async function page(body: string): Promise<Window> {
  frame = document.createElement("iframe");
  const loaded = new Promise<void>((resolve) => {
    frame!.onload = () => resolve();
  });
  frame.srcdoc = `<!doctype html><html lang="De-at"><body>${body}</body></html>`;
  document.body.append(frame);
  await loaded;
  return frame.contentWindow!;
}

const run = (win: Window, source: string): unknown =>
  JSON.parse((win as unknown as { eval(code: string): string }).eval(source));

const collect = (win: Window, segments = 1500, bytes = 204800, units = 2000) =>
  run(
    win,
    scripts.collect
      .replace("__MAX_SEG__", String(segments))
      .replace("__MAX_BYTES__", String(bytes))
      .replace("__MAX_UNITS__", String(units)),
  ) as { v: number; lang: string; n: number; texts: string[]; more: boolean };

const apply = (win: Window, offset: number, texts: string[]) =>
  run(
    win,
    scripts.apply.replace("__OFFSET__", String(offset)).replace("__TEXTS__", JSON.stringify(texts)),
  ) as { applied: number };

const show = (win: Window, translated: boolean) =>
  run(win, scripts.show.replace("__TRANSLATED__", String(translated))) as { applied: number };

const close = (win: Window) => run(win, scripts.close) as { applied: number };

const BODY = `
  <h1>Hallo Welt</h1>
  <p>Dies ist <b>ein</b> Absatz.</p>
  <pre>let code = "not text";</pre>
  <code>inline code</code>
  <script>var hidden = "script text";</script>
  <style>.x { color: red }</style>
  <textarea>draft text</textarea>
  <p class="notranslate">Markenname</p>
  <p translate="no">Nicht übersetzen</p>
  <p hidden>Versteckt</p>
  <p style="display:none">Auch versteckt</p>
  <p aria-hidden="true">Dekoration</p>
  <p>12345 — 67</p>
  <button>Senden</button>
`;

test("collect takes visible prose in reading order and skips code, controls and hidden text", async () => {
  const win = await page(BODY);
  const found = collect(win);
  expect(found.v).toBe(1);
  expect(found.lang).toBe("De-at");
  expect(found.more).toBe(false);
  expect(found.texts).toEqual(["Hallo Welt", "Dies ist", "ein", "Absatz.", "Senden"]);
  expect(found.n).toBe(found.texts.length);
});

test("apply writes translations back by handle and keeps the surrounding whitespace", async () => {
  const win = await page("<p>  Hallo Welt \n</p><p>Tschüss</p>");
  const found = collect(win);
  expect(found.texts).toEqual(["Hallo Welt", "Tschüss"]);
  expect(apply(win, 0, ["Hello world", "Goodbye"]).applied).toBe(2);
  const paragraphs = [...win.document.querySelectorAll("p")].map((p) => p.textContent);
  expect(paragraphs).toEqual(["  Hello world \n", "Goodbye"]);
});

test("a translation is text, never markup", async () => {
  const win = await page("<p>Hallo</p>");
  collect(win);
  apply(win, 0, ["<img src=x onerror=alert(1)><b>bold</b>"]);
  expect(win.document.querySelector("img")).toBeNull();
  expect(win.document.querySelector("b")).toBeNull();
  expect(win.document.querySelector("p")!.textContent).toBe(
    "<img src=x onerror=alert(1)><b>bold</b>",
  );
});

test("show original and show translation switch without another call", async () => {
  const win = await page("<p>Hallo</p><p>Welt</p>");
  collect(win);
  apply(win, 0, ["Hello", "World"]);
  const text = () => [...win.document.querySelectorAll("p")].map((p) => p.textContent);
  expect(text()).toEqual(["Hello", "World"]);
  expect(show(win, false).applied).toBe(2);
  expect(text()).toEqual(["Hallo", "Welt"]);
  expect(show(win, true).applied).toBe(2);
  expect(text()).toEqual(["Hello", "World"]);
  // Already showing it: nothing changes.
  expect(show(win, true).applied).toBe(0);
});

test("close restores the original text and forgets the collection", async () => {
  const win = await page("<p>Hallo</p><p>Welt</p>");
  collect(win);
  apply(win, 0, ["Hello", "World"]);
  expect(close(win).applied).toBe(2);
  expect([...win.document.querySelectorAll("p")].map((p) => p.textContent)).toEqual([
    "Hallo",
    "Welt",
  ]);
  // The state is gone: a later apply or show finds nothing.
  expect(apply(win, 0, ["x"]).applied).toBe(-1);
  expect(show(win, true).applied).toBe(-1);
  expect(close(win).applied).toBe(0);
});

test("a new collect first restores the previous translation", async () => {
  const win = await page("<p>Hallo</p>");
  collect(win);
  apply(win, 0, ["Hello"]);
  const again = collect(win);
  expect(again.texts).toEqual(["Hallo"]);
  expect(win.document.querySelector("p")!.textContent).toBe("Hallo");
});

test("text the page rewrote or removed is left alone", async () => {
  const win = await page("<p id=a>Hallo</p><p id=b>Welt</p><p id=c>Tag</p>");
  collect(win);
  apply(win, 0, ["Hello", "World", "Day"]);
  const doc = win.document;
  doc.getElementById("a")!.firstChild!.textContent = "Page wrote this";
  doc.getElementById("b")!.remove();
  expect(close(win).applied).toBe(1);
  expect(doc.getElementById("a")!.textContent).toBe("Page wrote this");
  expect(doc.getElementById("c")!.textContent).toBe("Tag");
});

test("apply ignores non-strings and handles beyond the collection", async () => {
  const win = await page("<p>Hallo</p>");
  collect(win);
  const result = run(
    win,
    scripts.apply.replace("__OFFSET__", "0").replace("__TEXTS__", JSON.stringify([7, "extra"])),
  ) as { applied: number };
  expect(result.applied).toBe(0);
  expect(win.document.querySelector("p")!.textContent).toBe("Hallo");
});

test("collect stops at the segment and byte ceilings and says there is more", async () => {
  const many = Array.from({ length: 30 }, (_, i) => `<p>Satz ${i}</p>`).join("");
  const win = await page(many);
  const capped = collect(win, 10);
  expect(capped.texts).toHaveLength(10);
  expect(capped.more).toBe(true);

  const bytes = collect(win, 1500, 40);
  expect(bytes.more).toBe(true);
  expect(bytes.texts.join("").length).toBeLessThanOrEqual(40);

  const wide = await page(`<p>${"a".repeat(30)}</p><p>${"b".repeat(5)}</p>`);
  // A node over the unit ceiling is skipped, not cut.
  expect(collect(wide, 1500, 204800, 20).texts).toEqual(["bbbbb"]);
});
