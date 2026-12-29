// T-1552: cookie banners are refused, and the new ad blocker rules break no website.
//
//   node scripts/fork/live/run.mjs scripts/fork/live/checklists/consent.mjs --keep-open
//
// Prints verdicts, outcome words and counts only. AdGuard for Windows may hide banners before
// Zephium sees them (then the outcome is "none"), so the first checks use own test pages on
// this computer; the websites afterwards show that nothing breaks.
import http from "node:http";

export const name = "Cookie banners and the new ad blocker rules";

const PORT = 8934;
// A name of its own, so the pages share nothing with other pages on localhost.
const HOME = `http://qa.localhost:${PORT}`;
const KEY = "blocker.cookie_banners";
const ANNOYANCES = "blocker.list.annoyances";
// Marks the websites this script opens, so a tab of the person is never closed.
const MARK = "#zephqa";
const st = { opened: new Set(), first: null, annoyances: null };
const nap = (ms) => new Promise((done) => setTimeout(done, ms));
const must = (ok, text) => {
  if (!ok) throw new Error(text);
};
const inv = async (ui, command, args = {}) =>
  (await ui.raw()).evaluate(
    ([c, x]) => window.__TAURI_INTERNALS__.invoke(c, x),
    [command, args],
  );
const tabs = async (ui) =>
  (await ui.raw()).evaluate(() => [
    ...new Map(
      [...document.querySelectorAll("[data-zephium-tab-url]")].map((e) => [
        e.dataset.zephiumTabId,
        { id: e.dataset.zephiumTabId, url: e.dataset.zephiumTabUrl },
      ]),
    ).values(),
  ]);
const mine = async (ui, url) => (await tabs(ui)).filter((t) => t.url.startsWith(url));
async function open(ui, url) {
  st.opened.add(url);
  await inv(ui, "browser_open_url", { url, newTab: true });
  for (let i = 0; i < 25; i += 1, await nap(200)) {
    if ((await mine(ui, url)).length) return;
  }
}
/** Closes only tabs whose address starts with an address this script opened. */
async function shut(ui, url) {
  for (const tab of await mine(ui, url)) await inv(ui, "tabs_close", { id: tab.id }).catch(() => {});
}
const outcomes = (log, since) =>
  log
    .lines(since)
    .map((l) => l.match(/cookie banner: (refused|essential|hidden|none|failed)/)?.[1])
    .filter(Boolean);
const setting = (ui, key = KEY) => inv(ui, "setting_get", { key });
const set = async (ui, value, key = KEY) => {
  await inv(ui, "setting_set", { key, value });
  await nap(800);
};

/** The page counts the clicks on its buttons and shows both counts in its title. */
const counter = (name) => `
const clicks = { accept: 0, reject: 0 };
const show = () => { document.title = "${name} accept=" + clicks.accept + " reject=" + clicks.reject; };
show();`;

/** A page with the banner of a well-known maker. */
const banner = (name) => `<!doctype html><title>${name}</title>
<body style="height:3000px"><h1>${name}</h1>
<div id="onetrust-consent-sdk"><div id="onetrust-banner-sdk" role="dialog" style="position:fixed;inset:auto 0 0;height:220px;background:#eee">
<p>We use cookies.</p>
<button id="onetrust-accept-btn-handler">Accept all</button>
<button id="onetrust-reject-all-handler">Reject all</button></div></div>
<script>${counter(name)}
const end = (word) => { clicks[word] += 1; show(); document.querySelector("#onetrust-consent-sdk").style.display = "none"; };
document.querySelector("#onetrust-accept-btn-handler").onclick = () => end("accept");
document.querySelector("#onetrust-reject-all-handler").onclick = () => end("reject");
</script>`;
/** The same banner with a password field in its own window: nothing may be pressed there. */
const secret = banner("ZEPH-QA secret").replace(
  "<p>We use cookies.</p>",
  '<input type="password" name="p"><p>We use cookies.</p>',
);
/** A notice with nothing but a button that agrees. */
const only = `<!doctype html><title>ZEPH-QA only</title><body style="height:3000px">
<div id="cookieChoiceInfo" style="position:fixed;inset:auto 0 0;height:120px;background:#eee">We use cookies.
<a id="cookieChoiceDismiss" href="#">Got it</a></div>
<script>${counter("ZEPH-QA only")}
document.querySelector("#cookieChoiceDismiss").onclick = () => { clicks.accept += 1; show(); return false; };
</script>`;

/** Opens a test page and returns what it counted. */
async function local(ui, path, wait = 6000) {
  const url = `${HOME}/${path}`;
  await open(ui, url);
  await nap(wait);
  const title = await ui.page(/ZEPH-QA/).raw().then((p) => p.title());
  await shut(ui, url);
  await nap(500);
  const found = title.match(/accept=(\d+) reject=(\d+)/);
  must(found, `the test page did not count: ${title}`);
  return { title, accept: Number(found[1]), reject: Number(found[2]) };
}

/** One visit of the banner page: the page's clicks must agree with the word in the log. */
async function refused(ui, log, note, label) {
  const since = log.mark();
  const page = await local(ui, "page");
  const words = outcomes(log, since);
  note(`${label}: ${page.title}; log: ${words.join(",")}`);
  must(page.accept === 0, `${label}: it agreed`);
  must(page.reject > 0, `${label}: no button was pressed, the log says ${words.join(",") || "nothing"}`);
  must(words.includes("refused"), `${label}: the log says otherwise`);
  must(
    !log.lines(since).some((l) => /cookie banner/.test(l) && l.includes("localhost")),
    `${label}: the address is in the log`,
  );
}

const SITES = [
  "bbc.com",
  "otto.de",
  "dhl.de",
  "heise.de",
  "spiegel.de",
  "theguardian.com/europe",
  "t-online.de",
  "zeit.de",
  "wetter.com",
  "kicker.de",
  "ikea.com/de/de/",
  "mediamarkt.de",
  "idealo.de",
  "web.de",
  "amazon.de",
  "youtube.com",
  "sparkasse.de",
  "github.com/login",
  "google.de",
];

export const checks = [
  {
    name: "1 a banner in the page is refused, never accepted",
    timeoutMs: 60_000,
    async run({ ui, log, note }) {
      st.first = await setting(ui).catch(() => null);
      st.annoyances = await setting(ui, ANNOYANCES).catch(() => null);
      st.server = http
        .createServer((q, r) => {
          r.setHeader("content-type", "text/html");
          r.end(
            q.url === "/secret" ? secret : q.url === "/only" ? only : banner("ZEPH-QA page"),
          );
        })
        .listen(PORT, "127.0.0.1");
      await set(ui, "false", ANNOYANCES);
      await refused(ui, log, note, "annoyances off");
      await set(ui, "true", ANNOYANCES);
      await nap(5000);
      await refused(ui, log, note, "annoyances on");
      await set(ui, st.annoyances ?? "false", ANNOYANCES);
    },
  },
  {
    name: "2 no button is pressed next to a password field, and none that only agrees",
    async run({ ui, log, note }) {
      const next = await local(ui, "secret");
      const since = log.mark();
      const agree = await local(ui, "only");
      const words = outcomes(log, since);
      note(`${next.title}; ${agree.title}; log: ${words.join(",")}`);
      must(next.accept + next.reject === 0, "a button was pressed beside a password field");
      must(agree.accept === 0, "it agreed");
      must(words.includes("hidden"), "the notice was not hidden");
      must(!words.includes("refused") && !words.includes("essential"), "the log claims a press");
    },
  },
  {
    name: "3 Off touches nothing, Refuse works again from the next page on",
    async run({ ui, note }) {
      await set(ui, "off");
      const off = await local(ui, "page");
      await set(ui, "refuse");
      const on = await local(ui, "page");
      note(`off: ${off.title}; refuse: ${on.title}`);
      must(off.accept + off.reject === 0, "Off still presses a button");
      must(on.reject > 0 && on.accept === 0, "Refuse does not work again");
    },
  },
  {
    name: "4 the count of refused banners goes up",
    async run({ ui, note }) {
      const found = await inv(ui, "profiles_get").catch(() => null);
      const profile = found?.current;
      if (!profile) return note("read it on the new tab page by hand");
      const seen = async () =>
        (await inv(ui, "blocker_stats", { profile })).bannersToday;
      const before = await seen();
      await local(ui, "page");
      const after = await seen();
      note(`${before} -> ${after}`);
      must(after > before, "it did not go up");
    },
  },
  {
    name: "5 usual websites: they open, scroll and no page is empty",
    // Four groups of 20 seconds each, plus reading and closing the pages.
    timeoutMs: 180_000,
    async run({ ui, log, note }) {
      const bad = [];
      // Every website once: Google and YouTube ask whether it is a robot after more visits.
      for (let at = 0; at < SITES.length; at += 5) {
        const group = SITES.slice(at, at + 5).map((site) => ({
          host: site.split("/")[0],
          url: `https://www.${site}`.replace("www.github", "github").replace(/(\.[a-z]+)$/, "$1/") + MARK,
        }));
        const since = log.mark();
        for (const { url } of group) await open(ui, url);
        await nap(20_000);
        note(`group log: ${outcomes(log, since).join(",") || "-"}`);
        for (const { host, url } of group) {
          const page = await ui
            .page(new RegExp(host.replace(/\./g, "\\."), "i"), { timeoutMs: 2000 })
            .raw()
            .catch(() => null);
          const seen = await page
            ?.evaluate(async () => {
              const high = document.documentElement.scrollHeight > innerHeight + 50;
              scrollTo({ top: 300, behavior: "instant" });
              await new Promise((r) => setTimeout(r, 300));
              return {
                text: document.body.innerText.length,
                scroll: !high || scrollY > 0 || document.body.scrollTop > 0,
                adguard: performance.getEntriesByType("resource").some((e) => e.name.includes("adguard")),
              };
            })
            .catch(() => null);
          note(
            `${host}: text ${seen?.text ?? "?"} scroll ${seen?.scroll ?? "?"}${seen?.adguard ? " adguard" : ""}`,
          );
          if (!seen || seen.text < 200) bad.push(host);
          // A website that rewrote its address keeps its tab: close it by hand.
          if (!(await mine(ui, url)).length) note(`${host}: tab not closed, its address changed`);
          await shut(ui, url);
          await nap(300);
        }
      }
      must(bad.length === 0, `look at: ${bad.join(", ")}`);
    },
  },
  {
    name: "6 clean up",
    async run({ ui, note }) {
      for (const url of st.opened) await shut(ui, url);
      if (st.first) await set(ui, st.first);
      if (st.server) await set(ui, st.annoyances ?? "false", ANNOYANCES);
      st.server?.close();
      note(`tabs left: ${(await tabs(ui)).length}`);
    },
  },
];

// By hand:
//  - A banner in a frame: spiegel.de and heise.de with AdGuard's filter not in the way, or the log word "hidden".
//  - The switch of a website (shield in the address field) off: the banner stays there.
//  - Only hide: the banner goes and the title of the test page does not change.
//  - A private window: works, and the count on the new tab page stays.
//  - New rules: sign-in, shop basket, video and a bank's start page look as before.
//  - Memory of the app before and after an update of the block lists.
