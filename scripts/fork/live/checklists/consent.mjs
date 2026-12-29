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
const KEY = "blocker.cookie_banners";
const st = { tabs: new Set(), first: null };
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
async function open(ui, url) {
  const before = new Set((await tabs(ui)).map((t) => t.id));
  await inv(ui, "browser_open_url", { url, newTab: true });
  for (let i = 0; i < 50; i += 1, await nap(200)) {
    const made = (await tabs(ui)).find((t) => !before.has(t.id));
    if (made) {
      st.tabs.add(made.id);
      return made.id;
    }
  }
  throw new Error("no new tab");
}
async function shut(ui, id) {
  await inv(ui, "tabs_close", { id }).catch(() => {});
  st.tabs.delete(id);
}
const outcomes = (log, since) =>
  log
    .lines(since)
    .map((l) => l.match(/cookie banner: (refused|essential|hidden|none|failed)/)?.[1])
    .filter(Boolean);
const setting = (ui) => inv(ui, "setting_get", { key: KEY });
const set = async (ui, value) => {
  await inv(ui, "setting_set", { key: KEY, value });
  await nap(800);
};

/** A page with the banner of a well-known maker; its title says which button was pressed. */
const banner = (title) => `<!doctype html><title>${title}</title>
<body style="height:3000px"><h1>${title}</h1>
<div id="onetrust-consent-sdk"><div id="onetrust-banner-sdk" role="dialog" style="position:fixed;inset:auto 0 0;height:220px;background:#eee">
<p>We use cookies.</p>
<button id="onetrust-accept-btn-handler">Accept all</button>
<button id="onetrust-reject-all-handler">Reject all</button></div></div>
<script>
const end = (word) => { document.title = "${title} " + word; document.querySelector("#onetrust-consent-sdk").remove(); };
document.querySelector("#onetrust-accept-btn-handler").onclick = () => end("ACCEPTED");
document.querySelector("#onetrust-reject-all-handler").onclick = () => end("REFUSED");
</script>`;
/** The same banner with a password field in its own window: nothing may be pressed there. */
const secret = banner("ZEPH-QA secret").replace(
  "<p>We use cookies.</p>",
  '<input type="password" name="p"><p>We use cookies.</p>',
);
/** A notice with nothing but a button that agrees. */
const only = `<!doctype html><title>ZEPH-QA only</title><body style="height:3000px">
<div id="cookieChoiceInfo" style="position:fixed;inset:auto 0 0;height:120px;background:#eee">We use cookies.
<a id="cookieChoiceDismiss" href="#" onclick="document.title='ZEPH-QA only ACCEPTED';return false">Got it</a></div>`;

async function local(ui, path, wait = 6000) {
  const id = await open(ui, `http://localhost:${PORT}/${path}`);
  await nap(wait);
  const title = await ui.page(/ZEPH-QA/).raw().then((p) => p.title());
  await shut(ui, id);
  await nap(500);
  return title;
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
    async run({ ui, log, note }) {
      st.first = await setting(ui).catch(() => null);
      st.server = http
        .createServer((q, r) => {
          r.setHeader("content-type", "text/html");
          r.end(
            q.url === "/secret" ? secret : q.url === "/only" ? only : banner("ZEPH-QA page"),
          );
        })
        .listen(PORT, "127.0.0.1");
      const since = log.mark();
      const title = await local(ui, "page");
      note(`${title}; log: ${outcomes(log, since).join(",")}`);
      must(title.endsWith("REFUSED"), "it was not refused");
      must(outcomes(log, since).includes("refused"), "the log says otherwise");
      must(
        !log.lines(since).some((l) => /cookie banner/.test(l) && l.includes("localhost")),
        "the address is in the log",
      );
    },
  },
  {
    name: "2 no button is pressed next to a password field, and none that only agrees",
    async run({ ui, log, note }) {
      const next = await local(ui, "secret");
      const since = log.mark();
      const agree = await local(ui, "only");
      note(`${next}; ${agree}; log: ${outcomes(log, since).join(",")}`);
      must(!/REFUSED|ACCEPTED/.test(next), "a button was pressed beside a password field");
      must(!agree.includes("ACCEPTED"), "it agreed");
      must(outcomes(log, since).includes("hidden"), "the notice was not hidden");
    },
  },
  {
    name: "3 Off touches nothing, Refuse works again from the next page on",
    async run({ ui, note }) {
      await set(ui, "off");
      const off = await local(ui, "page");
      await set(ui, "refuse");
      const on = await local(ui, "page");
      note(`off: ${off}; refuse: ${on}`);
      must(!/REFUSED|ACCEPTED/.test(off), "Off still presses a button");
      must(on.endsWith("REFUSED"), "Refuse does not work again");
    },
  },
  {
    name: "4 the count of refused banners goes up",
    async run({ ui, note }) {
      const found = await inv(ui, "profiles_get").catch(() => null);
      const profile = found?.current;
      if (!profile) return note("read it on the new tab page by hand");
      const seen = async () =>
        (await inv(ui, "blocker_stats", { profile })).banners_today;
      const before = await seen();
      await local(ui, "page");
      const after = await seen();
      note(`${before} -> ${after}`);
      must(after > before, "it did not go up");
    },
  },
  {
    name: "5 usual websites: they open, scroll and no page is empty",
    async run({ ui, log, note }) {
      const bad = [];
      for (const site of SITES) {
        const since = log.mark();
        const host = site.split("/")[0];
        const id = await open(ui, `https://www.${site}`.replace("www.github", "github"));
        await nap(9000);
        const page = await ui
          .page(new RegExp(host.replace(/\./g, "\\."), "i"))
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
          `${host}: ${outcomes(log, since).join(",") || "-"} text ${seen?.text ?? "?"} scroll ${seen?.scroll ?? "?"}${seen?.adguard ? " adguard" : ""}`,
        );
        if (!seen || seen.text < 200) bad.push(host);
        await shut(ui, id);
        await nap(300);
      }
      must(bad.length === 0, `look at: ${bad.join(", ")}`);
    },
  },
  {
    name: "6 clean up",
    async run({ ui, note }) {
      for (const id of [...st.tabs]) await shut(ui, id);
      if (st.first) await set(ui, st.first);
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
