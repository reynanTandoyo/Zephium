// CDP connections to the WebView2 debugging ports of a --qa-control start:
// frame_port = the main window, panel_port = the panel runtime's windows
// (panel, float card, mini, mail), page_port = web pages.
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

export function createConnections({ playwright, framePort, pagePort, panelPort, connectTimeoutMs = 20_000 }) {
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

  // Every Zephium interface window: the main runtime first, then the panel one.
  async function interfacePages() {
    const main = livePages(await connect("frame", framePort));
    if (panelPort === undefined) return main;
    return [...main, ...livePages(await connect("panel", panelPort))];
  }

  const connections = {
    async framePage() {
      const deadline = Date.now() + 20_000;
      for (;;) {
        if (typeof frameSelector === "number") {
          // Index 0 is the main window; only later indexes need the panel port.
          const main = livePages(await connect("frame", framePort));
          const page = main[frameSelector] ?? (frameSelector > 0 ? (await interfacePages())[frameSelector] : undefined);
          if (page) return page;
        } else {
          const test = matcher(frameSelector);
          for (const candidate of await interfacePages()) if (test(await titleOf(candidate))) return candidate;
        }
        if (Date.now() >= deadline) throw new Error("no matching Zephium interface window is open");
        await sleep(300);
      }
    },
    async floatPage() {
      if (panelPort === undefined) throw new Error("this Zephium reports no panel_port: the float window is out of reach");
      const page = await waitForPages("panel", panelPort, 20_000, async (pages) =>
        pages.find((candidate) => candidate.url().includes("/float.html")),
      );
      if (!page) throw new Error("the float window is not open on the panel port");
      return page;
    },
    async frameTitles() {
      return Promise.all((await interfacePages()).map(titleOf));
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
