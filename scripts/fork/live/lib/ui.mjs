// Element helpers for checklists: find things by accessible role and name
// (or text, label, test id), never by pixel. Two kinds of target:
//   ui.*            the Zephium interface (privileged frame, frame_port)
//   ui.page(match)  a web page (page_port), matched by title or address part
// Addresses are used for matching only and are never printed.
import { redact, redactError } from "./redact.mjs";

export const ROLES = new Set([
  "alert", "alertdialog", "application", "article", "banner", "button", "cell", "checkbox", "columnheader",
  "combobox", "complementary", "contentinfo", "definition", "dialog", "directory", "document", "feed", "figure",
  "form", "grid", "gridcell", "group", "heading", "img", "link", "list", "listbox", "listitem", "log", "main",
  "marquee", "math", "menu", "menubar", "menuitem", "menuitemcheckbox", "menuitemradio", "navigation", "none",
  "note", "option", "presentation", "progressbar", "radio", "radiogroup", "region", "row", "rowgroup",
  "rowheader", "scrollbar", "search", "searchbox", "separator", "slider", "spinbutton", "status", "switch", "tab",
  "table", "tablist", "tabpanel", "term", "textbox", "timer", "toolbar", "tooltip", "tree", "treegrid", "treeitem",
]);

const DEFAULT_TIMEOUT_MS = 10_000;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Target forms:
 *   "button:Settings"                role + accessible name (role must be a known ARIA role)
 *   "Settings"                       visible text
 *   { role, name, exact }            role + name
 *   { text } | { label } | { placeholder } | { testId } | { css }
 * Options (last argument of every helper): exact, nth (0-based), first, timeoutMs.
 */
export function locate(page, target, opts = {}) {
  let locator;
  if (typeof target === "string") {
    const split = target.indexOf(":");
    const role = split > 0 ? target.slice(0, split) : "";
    if (ROLES.has(role)) {
      locator = page.getByRole(role, { name: target.slice(split + 1), exact: opts.exact });
    } else {
      locator = page.getByText(target, { exact: opts.exact });
    }
  } else if (target && typeof target === "object") {
    const exact = target.exact ?? opts.exact;
    if (target.role) locator = page.getByRole(target.role, { name: target.name, exact });
    else if (target.text !== undefined) locator = page.getByText(target.text, { exact });
    else if (target.label !== undefined) locator = page.getByLabel(target.label, { exact });
    else if (target.placeholder !== undefined) locator = page.getByPlaceholder(target.placeholder, { exact });
    else if (target.testId !== undefined) locator = page.getByTestId(target.testId);
    else if (target.css !== undefined) locator = page.locator(target.css);
  }
  if (!locator) throw new Error("ui: unknown target; use \"role:name\", \"text\" or { role, name | text | label | testId | css }");
  if (typeof opts.nth === "number") locator = locator.nth(opts.nth);
  else if (opts.first) locator = locator.first();
  return locator;
}

export function describeTarget(target) {
  return redact(typeof target === "string" ? target : JSON.stringify(target), 120);
}

async function poll(description, timeoutMs, probe) {
  const deadline = Date.now() + timeoutMs;
  let last = "";
  for (;;) {
    try {
      const result = await probe();
      if (result === true) return;
      last = String(result);
    } catch (error) {
      last = redactError(error, 200);
    }
    if (Date.now() >= deadline) throw new Error(`ui.expect: ${description} not met in ${timeoutMs} ms (${redact(last, 200)})`);
    await sleep(250);
  }
}

/** Helpers bound to `getPage()`, which resolves the current Playwright page lazily. */
export function createHelpers(getPage, label) {
  const wrap = async (action, target, run) => {
    try {
      return await run(await getPage());
    } catch (error) {
      throw new Error(`ui.${action}(${describeTarget(target)}) on ${label}: ${redactError(error)}`);
    }
  };
  const timeoutOf = (opts) => opts?.timeoutMs ?? DEFAULT_TIMEOUT_MS;

  return {
    label,
    /** Raw Playwright page, for anything the helpers do not cover. */
    raw: () => getPage(),
    click: (target, opts = {}) =>
      wrap("click", target, (page) => locate(page, target, opts).click({ timeout: timeoutOf(opts) })),
    dblclick: (target, opts = {}) =>
      wrap("dblclick", target, (page) => locate(page, target, opts).dblclick({ timeout: timeoutOf(opts) })),
    fill: (target, value, opts = {}) =>
      wrap("fill", target, (page) => locate(page, target, opts).fill(String(value), { timeout: timeoutOf(opts) })),
    press: (key, target, opts = {}) =>
      wrap("press", target ?? "(page)", async (page) => {
        if (target === undefined) await page.keyboard.press(key);
        else await locate(page, target, opts).press(key, { timeout: timeoutOf(opts) });
      }),
    /** Visible text of the element. The caller decides whether to print it. */
    text: (target, opts = {}) =>
      wrap("text", target, async (page) => {
        const locator = locate(page, target, opts);
        await locator.waitFor({ state: "visible", timeout: timeoutOf(opts) });
        return (await locator.innerText({ timeout: timeoutOf(opts) })).trim();
      }),
    value: (target, opts = {}) =>
      wrap("value", target, (page) => locate(page, target, opts).inputValue({ timeout: timeoutOf(opts) })),
    count: (target, opts = {}) => wrap("count", target, (page) => locate(page, target, opts).count()),
    isVisible: (target, opts = {}) => wrap("isVisible", target, (page) => locate(page, target, opts).isVisible()),
    waitFor: (target, opts = {}) =>
      wrap("waitFor", target, (page) =>
        locate(page, target, opts).waitFor({ state: opts.state ?? "visible", timeout: timeoutOf(opts) }),
      ),
    title: () => wrap("title", "(page)", (page) => page.title()),

    /**
     * Wait until a condition holds, else fail. `what` is one of:
     *   { visible: true|false }, { text: string|RegExp }, { count: n },
     *   { enabled: true|false }, { checked: true|false }
     */
    expect: (target, what = { visible: true }, opts = {}) =>
      wrap("expect", target, async (page) => {
        const locator = locate(page, target, opts);
        const checks = [];
        if ("visible" in what) {
          checks.push([`visible=${what.visible}`, async () => (await locator.isVisible()) === what.visible]);
        }
        if ("count" in what) {
          checks.push([`count=${what.count}`, async () => (await locator.count()) === what.count]);
        }
        if ("text" in what) {
          checks.push([
            `text ${String(what.text)}`,
            async () => {
              const actual = (await locator.innerText({ timeout: 1000 })).trim();
              const ok = what.text instanceof RegExp ? what.text.test(actual) : actual.includes(String(what.text));
              return ok || `actual text has ${actual.length} characters`;
            },
          ]);
        }
        if ("enabled" in what) {
          checks.push([`enabled=${what.enabled}`, async () => (await locator.isEnabled({ timeout: 1000 })) === what.enabled]);
        }
        if ("checked" in what) {
          checks.push([`checked=${what.checked}`, async () => (await locator.isChecked({ timeout: 1000 })) === what.checked]);
        }
        if (checks.length === 0) throw new Error("expect: give visible, count, text, enabled or checked");
        for (const [description, probe] of checks) await poll(description, timeoutOf(opts), probe);
      }),
  };
}

/**
 * The ui object of a run: frame helpers plus `page()` / `pageTargets()` for web
 * pages. `connections` is created by connections.mjs.
 */
export function createUi(connections) {
  const frame = createHelpers(() => connections.framePage(), "frame");
  return {
    ...frame,
    /** Helpers for a web page target; match by title or address part (first match, or `nth`). */
    page(match, { nth = 0, timeoutMs = 15_000 } = {}) {
      const resolver = () => connections.pageTarget(match, { nth, timeoutMs });
      return createHelpers(resolver, `page target`);
    },
    /** Helpers for the float card window (approval card, QR card). */
    float: () => createHelpers(() => connections.floatPage(), "float window"),
    /** Titles of the open page targets (never their addresses). */
    pageTargets: () => connections.pageTitles(),
    /** Titles of the Zephium interface windows (main, mail, float, mini). */
    frameWindows: () => connections.frameTitles(),
    /** Use another Zephium interface window (title part or index) for the ui.* helpers. */
    useFrame: (match) => connections.selectFrame(match),
  };
}
