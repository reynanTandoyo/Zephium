import { afterAll, afterEach, beforeAll, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  watch: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
    mailWatch: native.watch,
  });
});

// Production CSP from desktop/tauri.conf.json app.security.csp
const PRODUCTION_CSP = [
  "default-src 'self'",
  "script-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: zephium-media: http://zephium-media.localhost zephium-preview: http://zephium-preview.localhost",
  "font-src 'self' data:",
  "connect-src ipc: http://ipc.localhost",
  "child-src 'none'",
  "frame-src 'none'",
  "media-src 'none'",
  "worker-src 'self'",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
].join("; ");

let cspMeta: HTMLMetaElement | null = null;

beforeAll(() => {
  cspMeta = document.createElement("meta");
  cspMeta.httpEquiv = "Content-Security-Policy";
  cspMeta.content = PRODUCTION_CSP;
  document.head.appendChild(cspMeta);
});

afterAll(() => {
  cspMeta?.remove();
  cspMeta = null;
});

afterEach(async () => {
  for (const mock of Object.values(native)) mock.mockReset();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

async function mountPage(...messages: ReturnType<typeof message>[]) {
  await page.viewport(1400, 900);
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf(messages));
  native.setFlags.mockResolvedValue(ok(null));
  const host = document.createElement("div");
  host.style.width = "1400px";
  host.style.height = "900px";
  document.body.appendChild(host);
  render(MailPage, { target: host });
  return host;
}

test("plain-text message paints with visible non-zero geometry under production CSP", async () => {
  const msg = message(1, { subject: "Plain hello" });
  native.message.mockResolvedValue(ok(body(msg, { html: null, text: "Hello plain world" })));
  const host = await mountPage(msg);
  try {
    const row = page.getByRole("button", { name: /Plain hello/u });
    await expect.element(row).toBeVisible();
    const listBefore = rect(host.querySelector(".listcol")!);
    await row.click();

    await expect.element(page.getByText("Hello plain world")).toBeVisible();
    const textEl = host.querySelector<HTMLElement>(".text")!;
    const box = rect(textEl);
    expect(box.width).toBeGreaterThan(0);
    expect(box.height).toBeGreaterThan(0);
    expect(textEl.checkVisibility()).toBe(true);
    expect(getComputedStyle(textEl).opacity).toBe("1");
    expect(textEl.textContent?.trim()).toBe("Hello plain world");
    expect(rect(host.querySelector(".listcol")!)).toEqual(listBefore);

    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["en", "de", "ru"]) {
        await applyLanguage(locale);
        expect(rect(textEl).height).toBeGreaterThan(0);
      }
    }
    const rowEl = row.element() as HTMLElement;
    rowEl.focus();
    expect(document.activeElement).toBe(rowEl);
  } finally {
    host.remove();
  }
});

test("HTML message iframe paints with non-zero size and fires load under production CSP", async () => {
  const msg = message(2, { subject: "HTML hello" });
  native.message.mockResolvedValue(
    ok(body(msg, { text: null, html: "<p>Hello <strong>HTML</strong> world</p>" })),
  );
  const host = await mountPage(msg);
  try {
    // srcdoc iframes can finish loading before vi.waitFor's 50 ms poll returns,
    // so attach the load listener as soon as the iframe node is inserted.
    let sawLoad = false;
    const observer = new MutationObserver(() => {
      const el = host.querySelector<HTMLIFrameElement>("iframe.html");
      if (el) {
        el.addEventListener(
          "load",
          () => {
            sawLoad = true;
          },
          { once: true },
        );
        observer.disconnect();
      }
    });
    observer.observe(host, { childList: true, subtree: true });

    const row = page.getByRole("button", { name: /HTML hello/u });
    await expect.element(row).toBeVisible();
    await row.click();

    await vi.waitFor(() => expect(host.querySelector("iframe.html")).not.toBeNull());
    const iframe = host.querySelector<HTMLIFrameElement>("iframe.html")!;
    if (!sawLoad) {
      await new Promise<void>((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error("iframe load timed out after 2s")), 2000);
        iframe.addEventListener(
          "load",
          () => {
            clearTimeout(timer);
            resolve();
          },
          { once: true },
        );
      });
    }
    observer.disconnect();

    const detailBox = rect(host.querySelector(".detail")!);
    const paneBox = rect(host.querySelector(".pane")!);
    const iframeBox = rect(iframe);
    expect(detailBox.height).toBeGreaterThan(0);
    expect(paneBox.height).toBeGreaterThan(0);
    expect(iframeBox.width).toBeGreaterThan(200);
    expect(iframeBox.height).toBeGreaterThanOrEqual(320);
  } finally {
    host.remove();
  }
});

test("message with no body shows the empty state visibly", async () => {
  const msg = message(3, { subject: "Empty mail" });
  native.message.mockResolvedValue(ok(body(msg, { text: null, html: null })));
  const host = await mountPage(msg);
  try {
    const row = page.getByRole("button", { name: /Empty mail/u });
    await expect.element(row).toBeVisible();
    await row.click();

    const empty = host.querySelector<HTMLElement>(".pane .empty");
    await vi.waitFor(() => expect(host.querySelector(".pane .empty")).not.toBeNull());
    const el = empty ?? host.querySelector<HTMLElement>(".pane .empty")!;
    expect(el.checkVisibility()).toBe(true);
    expect(rect(el).height).toBeGreaterThan(0);
  } finally {
    host.remove();
  }
});
