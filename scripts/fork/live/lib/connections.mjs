// CDP connections to the two WebView2 debugging ports of a --qa-control start:
// frame_port = the privileged Zephium interface, page_port = web pages.
// Connections open lazily on first use. Addresses are used for matching only.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { redactError } from "./redact.mjs";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const isBlank = (page) => {
  const url = page.url();
  return url === "about:blank" || url.startsWith("devtools:") || url === "";
};

function matcher(match) {
  if (match === undefined || match === null) return () => true;
  if (match instanceof RegExp) return (text) => match.test(text);
  const needle = String(match).toLowerCase();
  return (text) => text.toLowerCase().includes(needle);
}

async function titleOf(page) {
  try {
    return await page.title();
  } catch {
    return "";
  }
}

export function createConnections({ playwright, framePort, pagePort, connectTimeoutMs = 20_000 }) {
  const browsers = new Map();
  let frameSelector = 0;

  async function connect(kind, port) {
    if (browsers.has(kind)) return browsers.get(kind);
    const deadline = Date.now() + connectTimeoutMs;
    let lastError;
    for (;;) {
      try {
        const browser = await playwright.chromium.connectOverCDP(`http://127.0.0.1:${port}`, { timeout: 5_000 });
        browsers.set(kind, browser);
        return browser;
      } catch (error) {
        lastError = error;
        if (Date.now() >= deadline) break;
        await sleep(500);
      }
    }
    throw new Error(`could not attach to the ${kind} debugging port: ${redactError(lastError)}`);
  }

  const livePages = (browser) =>
    browser
      .contexts()
      .flatMap((context) => context.pages())
      .filter((page) => !page.isClosed() && !isBlank(page));

  async function waitForPages(kind, port, timeoutMs, pick) {
    const browser = await connect(kind, port);
    const deadline = Date.now() + timeoutMs;
    for (;;) {
      const found = await pick(livePages(browser));
      if (found) return found;
      if (Date.now() >= deadline) return null;
      await sleep(300);
    }
  }

  const connections = {
    async framePage() {
      const page = await waitForPages("frame", framePort, 20_000, async (pages) => {
        if (typeof frameSelector === "number") return pages[frameSelector];
        const test = matcher(frameSelector);
        for (const candidate of pages) if (test(await titleOf(candidate))) return candidate;
        return undefined;
      });
      if (!page) throw new Error("no Zephium interface window is open on the frame port");
      return page;
    },
    async frameTitles() {
      const browser = await connect("frame", framePort);
      return Promise.all(livePages(browser).map(titleOf));
    },
    selectFrame(match) {
      frameSelector = match;
    },
    async pageTarget(match, { nth = 0, timeoutMs = 15_000 } = {}) {
      const test = matcher(match);
      const page = await waitForPages("page", pagePort, timeoutMs, async (pages) => {
        const hits = [];
        for (const candidate of pages) {
          if (test(await titleOf(candidate)) || test(candidate.url())) hits.push(candidate);
        }
        return hits[nth];
      });
      if (!page) throw new Error("no web page target matched on the page port");
      return page;
    },
    async pageTitles() {
      const browser = await connect("page", pagePort);
      return Promise.all(livePages(browser).map(titleOf));
    },

    /** Failure screenshots of every connected target, into `dir`. Returns the file names. */
    async screenshotAll(dir, prefix) {
      mkdirSync(dir, { recursive: true });
      const written = [];
      for (const [kind, browser] of browsers) {
        let index = 0;
        for (const page of livePages(browser)) {
          const file = `${prefix}-${kind}-${index++}.png`;
          try {
            await page.screenshot({ path: join(dir, file), timeout: 5_000 });
            written.push(file);
          } catch {
            // a closed or hidden target: nothing to capture
          }
        }
      }
      return written;
    },
  };
  return connections;
}
