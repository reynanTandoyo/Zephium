// T-1548: settings, default apps, extensions and the official fixes of 28 December.
//
//   node scripts/fork/live/run.mjs scripts/fork/live/checklists/december.mjs --keep-open
//
// Prints verdicts and counts only, never a mail, an account name or an address. Nothing is
// sent, imported or subscribed, no Windows default is changed, and the last check puts
// everything back. Checks a script cannot do are listed at the end of the file.
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { APP_EXE } from "../lib/app.mjs";
import { settledTabIds } from "../lib/tabs.mjs";

export const name =
  "28 December: settings, default apps, extensions, official fixes";

const PORT = 8932;
const st = { tabs: new Set() };
const nap = (ms) => new Promise((done) => setTimeout(done, ms));
const must = (ok, text) => {
  if (!ok) throw new Error(text);
};
const inv = async (ui, command, args = {}) =>
  (await ui.raw()).evaluate(
    ([c, x]) => window.__TAURI_INTERNALS__.invoke(c, x),
    [command, args],
  );
const dom = async (ui, probe, arg) => (await ui.raw()).evaluate(probe, arg);
async function until(probe, text, limitMs = 10_000) {
  for (const end = Date.now() + limitMs; Date.now() < end; await nap(200)) {
    const value = await probe();
    if (value) return value;
  }
  throw new Error(text);
}

async function settings(ui, page) {
  await inv(ui, "run_command", { id: "browser.settings" });
  await nap(700);
  await (
    await ui.raw()
  )
    .locator(".settings-nav-item", { hasText: new RegExp(`^\\s*${page}\\s*$`) })
    .first()
    .click();
  await nap(900);
}
const pageText = (ui) =>
  dom(
    ui,
    () => document.querySelector("main")?.innerText ?? document.body.innerText,
  );

/** Opens an own tab and remembers it for the clean-up. */
async function tab(ui, url) {
  const before = await settledTabIds(() => tabs(ui));
  await inv(ui, "browser_open_url", { url, newTab: true });
  const made = await until(
    async () => (await tabs(ui)).find((t) => !before.has(t.id)),
    "no new tab",
  );
  st.tabs.add(made.id);
  await nap(2500);
  return made.id;
}
const tabs = (ui) =>
  dom(ui, () => [
    ...new Map(
      [...document.querySelectorAll("[data-zephium-tab-url]")].map((e) => [
        e.dataset.zephiumTabId,
        { id: e.dataset.zephiumTabId, url: e.dataset.zephiumTabUrl },
      ]),
    ).values(),
  ]);

/** Hands something to Zephium the way another program does. */
const hand = (argument) =>
  spawn(APP_EXE, [argument], { detached: true, stdio: "ignore" }).unref();

export const checks = [
  {
    name: "1 default apps: three rows with the state Windows reports",
    async run({ ui, note }) {
      const s = await inv(ui, "default_browser_status");
      note(
        `browsing ${s.is_default}, email ${s.mail_default}, calendar ${s.calendar_default}`,
      );
      must(
        s.is_default === true,
        "Windows has Zephium as the browser, the answer is no",
      );
      must(
        typeof s.mail_default === "boolean" &&
          typeof s.calendar_default === "boolean",
        "mail or calendar has no state",
      );
      await settings(ui, "General");
      const text = await pageText(ui);
      for (const word of ["Default apps", "Browsing", "Email", "Calendar"])
        must(text.includes(word), `no ${word}`);
    },
  },
  {
    name: "2 profiles: a sentence, no label with one profile, 12 icons, own colours",
    async run({ ui, note }) {
      await settings(ui, "Profiles");
      const text = await pageText(ui);
      must(
        text.includes("keeps work and private apart"),
        "the sentence is missing",
      );
      must(!text.includes("This window"), "the old label is there");
      await (
        await ui.raw()
      )
        .getByRole("button", { name: /Edit/ })
        .first()
        .click();
      await nap(900);
      const seen = await dom(ui, () => {
        const box = document.querySelector('[role="dialog"]');
        const tiles = [
          ...(box?.querySelectorAll("button[aria-pressed]") ?? []),
        ];
        return {
          icons: tiles.filter(
            (b) =>
              b.querySelector('svg[viewBox="0 0 24 24"]') &&
              /\d/.test(b.ariaLabel ?? ""),
          ).length,
          text: box?.innerText.includes("Original colour") ?? false,
          size: box && [box.offsetWidth, box.offsetHeight].join("x"),
        };
      });
      note(JSON.stringify(seen));
      must(seen.icons === 12, `${seen.icons} icons`);
      must(seen.text, "the colour control does not say Original colour");
      await ui.press("Escape");
    },
  },
  {
    name: "3 accounts: the three tabs have the same card and the same rows",
    async run({ ui, note }) {
      await settings(ui, "Accounts");
      const seen = [];
      for (const part of ["Accounts", "Mailboxes", "Calendars"]) {
        await (
          await ui.raw()
        )
          .getByRole("radio", { name: part, exact: true })
          .click();
        await nap(1500);
        seen.push(
          await dom(ui, () => {
            const box = (e) =>
              e &&
              [e.getBoundingClientRect().x, e.getBoundingClientRect().width]
                .map(Math.round)
                .join("+");
            const rows = [...document.querySelectorAll(".account-row")].filter(
              (e) => e.getClientRects().length,
            );
            const add = [...document.querySelectorAll(".add-row")].filter(
              (e) => e.getClientRects().length,
            );
            return {
              rows: rows.length,
              row: box(rows[0]),
              top: rows[0] && Math.round(rows[0].getBoundingClientRect().y),
              height:
                rows[0] && Math.round(rows[0].getBoundingClientRect().height),
              add: add.length,
            };
          }),
        );
      }
      note(JSON.stringify(seen));
      must(
        seen.every((s) => s.rows > 0 && s.add === 1),
        "a tab has no shared rows or not one add row",
      );
      must(
        new Set(seen.map((s) => `${s.row} ${s.height}`)).size === 1,
        "the rows differ",
      );
    },
  },
  {
    name: "4 about: no link buttons",
    async run({ ui }) {
      await settings(ui, "About");
      const text = await pageText(ui);
      for (const word of ["Discord", "YouTube", "GitHub"])
        must(!text.includes(word), `${word} is there`);
      must(
        (await ui.count({ role: "navigation", name: "Zephium on the web" })) ===
          0,
        "the links are there",
      );
    },
  },
  {
    name: "5 extensions: hide one icon, it keeps working, show it again",
    async run({ ui, note }) {
      await inv(ui, "run_command", { id: "browser.return" });
      await nap(800);
      const list = await inv(ui, "web_extension_list").catch(() => null);
      const all = list ?? [];
      const one =
        all.find((e) => e.enabled && !e.hidden && /keepa/i.test(e.name)) ??
        all.find((e) => e.enabled && !e.hidden);
      must(one, "no extension with an icon");
      st.extension = one.id;
      // Counts the pinned icons of the sidebar that are on screen.
      const icons = () =>
        dom(
          ui,
          () =>
            [...document.querySelectorAll("[data-pinned-extension]")].filter(
              (e) => e.getClientRects().length,
            ).length,
        );
      const before = await icons();
      await inv(ui, "web_extension_set_hidden", { id: one.id, hidden: true });
      await nap(1500);
      const afterHide = await icons();
      const now = (await inv(ui, "web_extension_list")).find(
        (e) => e.id === one.id,
      );
      note(
        `sidebar icons ${before} before Hide, ${afterHide} after Hide, still on: ${now?.enabled}`,
      );
      await inv(ui, "web_extension_set_hidden", { id: one.id, hidden: false });
      await nap(1200);
      const afterUndo = await icons();
      note(`sidebar icons ${afterUndo} after Undo`);
      must(before > 0, "no extension icon in the sidebar");
      must(
        afterHide === before - 1 && now?.enabled !== false,
        "the icon did not go, or the extension was switched off",
      );
      must(afterUndo === before, "the icon did not come back after Undo");
    },
  },
  {
    name: "6 a mail link from another program opens a filled message, nothing is sent",
    async run({ ui, log, note }) {
      const since = log.mark();
      hand("mailto:zeph-qa@example.invalid?subject=ZEPH-QA%20link");
      await log.expect(/outside: kind=mail/, { since, timeoutMs: 15_000 });
      await until(
        () =>
          dom(ui, () =>
            [...document.querySelectorAll("input")].some(
              (i) => i.value === "ZEPH-QA link",
            ),
          ),
        "no message window",
      );
      note(
        log.lines(since).filter((l) => /outside:/.test(l)).length +
          " log line, without the address",
      );
      must(
        !log.lines(since).some((l) => l.includes("example.invalid")),
        "the address is in the log",
      );
    },
  },
  {
    name: "7 a webcal link fills the subscribe form, nothing is subscribed",
    async run({ ui, log }) {
      const since = log.mark();
      hand("webcal://example.invalid/zeph-qa.ics");
      await log.expect(/outside: kind=webcal/, { since, timeoutMs: 15_000 });
      await until(
        () =>
          dom(ui, () =>
            [...document.querySelectorAll("input")].some((i) =>
              i.value.includes("example.invalid/zeph-qa.ics"),
            ),
          ),
        "the form is empty",
      );
    },
  },
  {
    name: "8 a calendar file shows its events and asks first; a broken one says so",
    async run({ ui, log }) {
      st.dir = mkdtempSync(join(tmpdir(), "zeph-qa-"));
      const file = join(st.dir, "zeph-qa.ics");
      const event = (n) =>
        `BEGIN:VEVENT\r\nUID:zeph-qa-${n}@example.invalid\r\nDTSTAMP:20270101T000000Z\r\nDTSTART;VALUE=DATE:2027010${n}\r\nSUMMARY:ZEPH-QA event ${n}\r\nEND:VEVENT\r\n`;
      writeFileSync(
        file,
        `BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//zeph//qa//\r\n${event(1)}${event(2)}END:VCALENDAR\r\n`,
      );
      let since = log.mark();
      hand(file);
      await log.expect(/outside: kind=ics/, { since, timeoutMs: 15_000 });
      await until(
        async () =>
          (await dom(ui, () => document.body.innerText)).includes(
            "ZEPH-QA event 2",
          ),
        "the events are not shown",
      );
      must(
        !log.lines(since).some((l) => l.includes("import_outside")),
        "it was imported without a click",
      );
      const broken = join(st.dir, "broken.ics");
      writeFileSync(broken, "not a calendar");
      since = log.mark();
      hand(broken);
      await until(
        async () =>
          (await dom(ui, () => document.body.innerText)).includes(
            "could not be read",
          ),
        "no message for the broken file",
      );
    },
  },
  {
    name: "9 localhost opens without https",
    async run({ ui }) {
      st.server = http
        .createServer((_, r) => r.end("<title>ZEPH-QA local</title>ok"))
        .listen(PORT, "127.0.0.1");
      const id = await tab(ui, `http://localhost:${PORT}/`);
      await until(
        async () =>
          (await tabs(ui)).some(
            (t) => t.id === id && t.url?.startsWith(`http://localhost:${PORT}`),
          ),
        "not over http",
      );
    },
  },
  {
    name: "10 an add-on page of the Edge store leads to the Chrome Web Store",
    async run({ ui }) {
      const id = await tab(
        ui,
        "https://microsoftedge.microsoft.com/addons/detail/keepa-amazon-price-tra/fjbnpjnmmknbnhfcppafnmmnjdmbopkl",
      );
      await ui
        .click("button:Zephium installs from the Chrome Web Store", {
          first: true,
          timeoutMs: 15_000,
        })
        .catch(() =>
          ui.click("Find in Chrome Web Store", {
            first: true,
            timeoutMs: 5_000,
          }),
        );
      await until(
        async () =>
          (await tabs(ui)).some(
            (t) =>
              t.id === id &&
              t.url?.startsWith("https://chromewebstore.google.com/search/"),
          ),
        "not in the Chrome Web Store",
        15_000,
      );
    },
  },
  {
    name: "11 free copy: found for a PubMed article with a free copy, a clear word for a normal page",
    timeoutMs: 90_000,
    async run({ ui, log, note }) {
      const since = log.mark();
      // PubMed 16060722: PLoS Medicine 2005, DOI 10.1371/journal.pmed.0020124, free copy in PMC1182327.
      const article = await tab(
        ui,
        "https://pubmed.ncbi.nlm.nih.gov/16060722/",
      );
      await nap(3000);
      must(
        !log.lines(since).some((l) => l.includes("free copy")),
        "it asked without a click",
      );
      const first = await inv(ui, "free_copy_find", { tab: article });
      const plain = await inv(ui, "free_copy_find", {
        tab: await tab(ui, "https://example.com/"),
      });
      const word = (x) =>
        x?.kind ?? x?.outcome ?? Object.keys(x ?? {})[0] ?? String(x);
      note(`article: ${word(first)}, normal page: ${word(plain)}`);
      must(/found/.test(word(first)), "nothing found");
      must(/no_article/.test(word(plain)), "a normal page is not told apart");
    },
  },
  {
    name: "12 clean up",
    async run({ ui, note }) {
      for (const id of st.tabs)
        await inv(ui, "tabs_close", { id }).catch(() => {});
      if (st.extension)
        await inv(ui, "web_extension_set_hidden", {
          id: st.extension,
          hidden: false,
        }).catch(() => {});
      st.server?.close();
      if (st.dir) rmSync(st.dir, { recursive: true, force: true });
      await nap(800);
      const left = (await tabs(ui)).filter((t) => st.tabs.has(t.id)).length;
      note(`test tabs left ${left}`);
    },
  },
];

// By hand, in the same pass:
//  - Hide in the menu of an icon, with Undo, also in the collapsed sidebar; the tab list must not jump.
//  - Close the test message of check 6 without saving a draft.
//  - The mail link again while Zephium is closed.
//  - Colour and icon of a profile: choose, save, restart, put back.
//  - Outside AI app: a link that needs a new tab gives its address, in front and in the background.
//  - Downloads: normal, large and resumed; search in page; pointing at a link; sleeping tabs.
//  - Bitwarden and the passkey page close their windows; a video in picture-in-picture; YouTube.
//  - Import with the other browser open.
