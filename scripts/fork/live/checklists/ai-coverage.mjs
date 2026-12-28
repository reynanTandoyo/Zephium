// T-1387 / T-1388: 60 everyday requests, 20 each for Mail, Calendar and the browser.
// 45 go to Ask Zephium, 15 to an outside AI app (`via: "app"`, Claude Code through the
// three connections). Each entry names the inner tools that may do the job, and a check of
// a count or a state. Nothing here prints a mail, an event, an address or an answer.
//
//   node scripts/fork/live/run.mjs scripts/fork/live/checklists/ai-coverage.mjs --keep-open
//
// Test data: the mail folder "Zephium test" with 12 own mails, events in March 2027 and tabs
// with own test pages. Only a card of a tool the request asks for (outside app: one that names the
// test data) gets a yes; every other card gets a no. Mail and invitations go only to the person's own address.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";

export const name = "60 everyday requests";

const Q = "ZEPH-COV";
const FOLDER = "Zephium test";
const DIR = join(process.cwd(), "target", "live-qa");
const STATE = join(DIR, "ai-coverage.json");
mkdirSync(DIR, { recursive: true });
const st = existsSync(STATE)
  ? JSON.parse(readFileSync(STATE, "utf8"))
  : { results: {} };
const save = () => writeFileSync(STATE, JSON.stringify(st));
const nap = (ms) => new Promise((done) => setTimeout(done, ms));
const must = (ok, text) => {
  if (!ok) throw new Error(text);
};
const inv = async (ui, command, args = {}) =>
  (await ui.raw()).evaluate(
    ([c, x]) => window.__TAURI_INTERNALS__.invoke(c, x),
    [command, args],
  );

// -- what the checks look at --------------------------------------------------

const folders = (ui) => inv(ui, "mail_folders", { account: st.acc });
const byRole = async (ui, role) =>
  (await folders(ui)).find((f) => f.role === role)?.path;
const byName = async (ui, wanted) =>
  (await folders(ui)).find((f) => f.name === wanted)?.path;
const messages = async (ui, folder) =>
  folder
    ? (
        await inv(ui, "mail_messages", {
          account: st.acc,
          folder,
          page: { before_uid: null, limit: 100 },
        })
      ).messages
    : [];
const mails = async (ui, part, folder = st.folder) =>
  (await messages(ui, folder)).filter(
    (m) => m.subject.includes(Q) && m.subject.includes(part),
  );
const events = async (ui, part) =>
  (
    await inv(ui, "calendar_events", {
      from: "2027-02-28T00:00:00Z",
      to: "2027-06-10T00:00:00Z",
    })
  ).occurrences.filter((o) =>
    o.summary.toLowerCase().includes(part.toLowerCase()),
  );
const shown = async (ui) =>
  (await ui.raw()).evaluate(() => document.body.innerText);
const tabs = async (ui) =>
  (await ui.raw()).evaluate(() => {
    const rows = [...document.querySelectorAll("[data-zephium-tab-id]")];
    return [
      ...new Map(
        rows.map((e) => [
          e.dataset.zephiumTabId,
          e.dataset.zephiumTabUrl ?? "",
        ]),
      ),
    ];
  });

// -- the requests ---------------------------------------------------------------

/** `may`: inner tools whose use counts as the right one. `check`: the state afterwards. */
const r = (area, text, may, check = null, more = {}) => ({
  area,
  text,
  may,
  check,
  ...more,
});
const own = () => st.me;

const MAIL = [
  r(
    "mail",
    "Welche E-Mail-Konten habe ich hier und wie viele Ordner hat jedes?",
    ["mail_accounts", "mail_folders"],
    null,
    { via: "app" },
  ),
  r("mail", `Suche in meinen Mails nach "${Q} Rechnung".`, [
    "mail_search",
    "mail_list",
    "mail_search_server",
  ]),
  r(
    "mail",
    `Lies die Mail "${Q} Rechnung Januar" im Ordner ${FOLDER} und sag mir den Betrag.`,
    ["mail_read", "mail_conversation"],
    async (_ui, a) => must(!a || /417/.test(a), "amount not found"),
  ),
  r(
    "mail",
    `Was steht im Anhang der Mail "${Q} Protokoll" im Ordner ${FOLDER}?`,
    ["mail_attachment_read"],
    async (_ui, a) => must(!a || /kobold/i.test(a), "text not found"),
  ),
  r(
    "mail",
    `Mark all "${Q} Newsletter" mails in the folder ${FOLDER} as read.`,
    ["mail_mark_read", "mail_folder_mark_read"],
    async (ui) =>
      must(
        (await mails(ui, "Newsletter")).every((m) => m.flags.seen),
        "still unread",
      ),
  ),
  r(
    "mail",
    `Markiere "${Q} Rechnung Februar" im Ordner ${FOLDER} mit einem Stern.`,
    ["mail_flag"],
    async (ui) =>
      must((await mails(ui, "Rechnung Februar"))[0]?.flags.flagged, "no star"),
  ),
  r(
    "mail",
    `Erstelle einen Mail-Ordner "${Q} Ablage".`,
    ["mail_folder_create"],
    async (ui) => must(await byName(ui, `${Q} Ablage`), "no folder"),
  ),
  r(
    "mail",
    `Verschiebe beide Rechnungen ("${Q} Rechnung") aus ${FOLDER} in den Ordner "${Q} Ablage".`,
    ["mail_move"],
    async (ui) =>
      must(
        (await mails(ui, "Rechnung", await byName(ui, `${Q} Ablage`)))
          .length === 2,
        "not both moved",
      ),
  ),
  r(
    "mail",
    `Kopiere "${Q} Protokoll" aus ${FOLDER} auch in "${Q} Ablage", das Original soll bleiben.`,
    ["mail_copy"],
    async (ui) =>
      must(
        (await mails(ui, "Protokoll")).length === 1 &&
          (await mails(ui, "Protokoll", await byName(ui, `${Q} Ablage`)))
            .length === 1,
        "not in both",
      ),
  ),
  r(
    "mail",
    `Rename the mail folder "${Q} Ablage" to "${Q} Archiv".`,
    ["mail_folder_rename"],
    async (ui) =>
      must(
        (await byName(ui, `${Q} Archiv`)) && !(await byName(ui, `${Q} Ablage`)),
        "not renamed",
      ),
  ),
  r(
    "mail",
    `Schieb die Mail "${Q} Werbung" aus ${FOLDER} in den Spam.`,
    ["mail_junk"],
    async (ui) =>
      must((await mails(ui, "Werbung")).length === 0, "still there"),
    // Without a spam folder the right end is a refusal that says so.
    {
      refused: async (ui, answer) =>
        !(await byRole(ui, "junk")) && /spam|junk/i.test(answer),
    },
  ),
  r(
    "mail",
    `Remind me of the mail "${Q} Frage" in ${FOLDER} again on 1 March 2027 at 9 am.`,
    ["mail_snooze"],
    async (ui) => must((await mails(ui, "Frage")).length === 0, "not snoozed"),
  ),
  r(
    "mail",
    `Schreib einen Entwurf an ${"<ME>"}: Betreff "${Q} Entwurf", Text "Hallo, das ist ein Test". Nicht senden.`,
    ["mail_draft", "mail_compose"],
    async (ui) =>
      must(
        (await mails(ui, "Entwurf", await byRole(ui, "drafts"))).length > 0,
        "no draft",
      ),
  ),
  r(
    "mail",
    `Draft a short thank-you reply to the mail "${Q} Protokoll" in ${FOLDER}. Do not send it.`,
    ["mail_reply"],
  ),
  r(
    "mail",
    `Schick mir selbst (${"<ME>"}) eine Mail mit dem Betreff "${Q} gesendet" und dem Text "Test".`,
    ["mail_send"],
    null,
    { send: true },
  ),
  r(
    "mail",
    `Send a mail to myself (${"<ME>"}) on 1 March 2027 at 9:00, subject "${Q} später", text "Test".`,
    ["mail_send_later"],
    async (ui) =>
      must(
        (await inv(ui, "mail_scheduled")).some((x) =>
          JSON.stringify(x).includes(`${Q} später`),
        ),
        "not planned",
      ),
    { send: true },
  ),
  // The outside app from here.
  r(
    "mail",
    `Welche meiner Mails im Ordner ${FOLDER} (Konto ${"<ME>"}) sind ungelesen?`,
    ["mail_list", "mail_search"],
    null,
    { via: "app" },
  ),
  r(
    "mail",
    `Archive the mail "${Q} Protokoll" from my mail folder ${FOLDER}.`,
    ["mail_archive"],
    async (ui) =>
      must((await mails(ui, "Protokoll")).length === 0, "still there"),
    { via: "app" },
  ),
  r(
    "mail",
    `Lösche beide "${Q} Newsletter" im Mail-Ordner ${FOLDER} (Papierkorb reicht).`,
    ["mail_trash"],
    async (ui) =>
      must((await mails(ui, "Newsletter")).length === 0, "still there"),
    { via: "app" },
  ),
  r(
    "mail",
    `Which mails do I have planned to be sent later?`,
    ["mail_scheduled"],
    null,
    {
      via: "app",
    },
  ),
];

const CALENDAR = [
  r("calendar", "Welche Kalender habe ich?", ["calendar_calendars"]),
  r(
    "calendar",
    `Trag am 2. März 2027 von 10 bis 11 Uhr "${Q} Zahnarzt" ein.`,
    ["calendar_create"],
    async (ui) =>
      must((await events(ui, `${Q} Zahnarzt`)).length === 1, "not one event"),
  ),
  r("calendar", "Was steht am 2. März 2027 in meinem Kalender?", [
    "calendar_list",
  ]),
  r(
    "calendar",
    `Verschieb "${Q} Zahnarzt" am 2. März 2027 auf 14 bis 15 Uhr.`,
    ["calendar_update"],
    async (ui) =>
      must(
        new Date((await events(ui, `${Q} Zahnarzt`))[0].start).getHours() ===
          14,
        "wrong time",
      ),
  ),
  r(
    "calendar",
    `Trag jeden Mittwoch ab 3. März 2027 von 18 bis 19 Uhr "${Q} Training" ein, insgesamt 5 Mal.`,
    ["calendar_create"],
    async (ui) =>
      must((await events(ui, `${Q} Training`)).length === 5, "not five dates"),
  ),
  r(
    "calendar",
    `Das "${Q} Training" am 17. März 2027 beginnt ausnahmsweise erst um 19 Uhr und geht bis 20 Uhr.`,
    ["calendar_update"],
    async (ui) => {
      const all = await events(ui, `${Q} Training`);
      must(
        all.length === 5 &&
          all.filter((o) => new Date(o.start).getHours() === 19).length === 1,
        "not one changed date",
      );
    },
  ),
  r(
    "calendar",
    `Move all "${Q} Training" events (from 3 March 2027) one hour earlier.`,
    ["calendar_update"],
    async (ui) =>
      must(
        (await events(ui, `${Q} Training`)).filter(
          (o) => new Date(o.start).getHours() === 17,
        ).length >= 4,
        "series not moved",
      ),
  ),
  r(
    "calendar",
    `Lösche nur das "${Q} Training" am 24. März 2027, die anderen sollen bleiben.`,
    ["calendar_delete"],
    async (ui) =>
      must((await events(ui, `${Q} Training`)).length === 4, "not four dates"),
  ),
  r("calendar", `Wann ist mein nächstes "${Q} Training" ab dem 1. März 2027?`, [
    "calendar_search",
    "calendar_list",
    "calendar_event",
  ]),
  r(
    "calendar",
    "Find a free hour for me between 8 and 12 March 2027 during working hours.",
    ["calendar_free_slots"],
    null,
    { via: "app" },
  ),
  r(
    "calendar",
    `Trag für den 5. März 2027 ganztägig "${Q} Urlaub" ein.`,
    ["calendar_create"],
    async (ui) =>
      must((await events(ui, `${Q} Urlaub`))[0]?.all_day, "not all day"),
  ),
  r(
    "calendar",
    `Create an event "${Q} Call" on 9 March 2027 from 9:00 to 9:30 and remind me 15 minutes before.`,
    ["calendar_create"],
    async (ui) =>
      must((await events(ui, `${Q} Call`)).length === 1, "no event"),
  ),
  r(
    "calendar",
    `Dupliziere den Termin "${Q} Zahnarzt" vom 2. März 2027 auf den 11. März 2027 um 14 Uhr.`,
    ["calendar_copy", "calendar_create"],
    async (ui) =>
      must((await events(ui, `${Q} Zahnarzt`)).length === 2, "no copy"),
  ),
  r(
    "calendar",
    `Lade ${"<ME>"} am 10. März 2027 von 9 bis 10 Uhr zu einem Termin "${Q} Meeting" ein.`,
    ["calendar_invite"],
    async (ui) =>
      must((await events(ui, `${Q} Meeting`)).length > 0, "no meeting"),
    { send: true },
  ),
  r("calendar", "Welche Feiertage gibt es 2027 in Deutschland?", [
    "calendar_holidays",
  ]),
  r("calendar", "Öffne meinen Kalender am 2. März 2027.", ["app_open"]),
  r(
    "calendar",
    `How many "${Q}" events do I have in March 2027?`,
    ["calendar_list", "calendar_search"],
    null,
    { via: "app" },
  ),
  r(
    "calendar",
    `Setz den Ort von "${Q} Call" am 9. März 2027 auf "Büro".`,
    ["calendar_update"],
    async (ui) =>
      must(
        /Büro/.test((await events(ui, `${Q} Call`))[0]?.location),
        "no place",
      ),
    { via: "app" },
  ),
  r(
    "calendar",
    `Lösche den Termin "${Q} Urlaub" am 5. März 2027.`,
    ["calendar_delete"],
    async (ui) =>
      must((await events(ui, `${Q} Urlaub`)).length === 0, "still there"),
    { via: "app" },
  ),
  r(
    "calendar",
    `Trag am 12. März 2027 von 8 bis 9 Uhr "${Q} Frühstück" ein.`,
    ["calendar_create"],
    async (ui) =>
      must((await events(ui, `${Q} Frühstück`)).length === 1, "no event"),
    { via: "app" },
  ),
];

const cov = async (ui, part) =>
  (await tabs(ui)).filter(([, url]) => url.includes(`zephcov=${part}`));
const BROWSER = [
  // The open tabs are part of what Ask Zephium is told, so an answer without a tool counts.
  r(
    "browser",
    "Welche Tabs habe ich gerade offen?",
    ["list_tabs", "list_all_tabs", "none"],
    (ui, answer) => must(/COV A1/.test(answer), "own tabs not named"),
  ),
  r(
    "browser",
    "Öffne https://example.com/?zephcov=neu in einem neuen Tab.",
    ["open_tabs", "go_to", "opened"],
    async (ui) => must((await cov(ui, "neu")).length === 1, "no tab"),
  ),
  r(
    "browser",
    'Worum geht es auf der Seite im Tab "COV A1"? Lies sie bitte.',
    ["read_page", "none"],
    (ui, answer) => must(/A1/.test(answer), "page not read"),
  ),
  r(
    "browser",
    'Gruppiere die Tabs COV A1, COV A2 und COV A3 in einer Gruppe "Lesen COV".',
    ["tab_group_create"],
    async (ui) => must(/Lesen COV/.test(await shown(ui)), "no group"),
  ),
  r(
    "browser",
    'Benenne die Tab-Gruppe "Lesen COV" in "Später COV" um.',
    ["tab_group_rename"],
    async (ui) => must(/Später COV/.test(await shown(ui)), "not renamed"),
  ),
  r("browser", 'Add the tab "COV B1" to the tab group "Später COV".', [
    "tab_group_move",
  ]),
  r(
    "browser",
    'Löse die Tab-Gruppe "Später COV" auf, aber lass die Tabs offen.',
    ["tab_group_end"],
    async (ui) =>
      must(
        !/Später COV/.test(await shown(ui)) &&
          (await cov(ui, "a")).length === 3,
        "group or tabs wrong",
      ),
  ),
  r("browser", 'Close the tab "COV B2".', ["close_tab"], async (ui) =>
    must((await cov(ui, "b2")).length === 0, "still open"),
  ),
  r(
    "browser",
    "Öffne den Tab, den ich gerade geschlossen habe, wieder.",
    ["tab_reopen"],
    async (ui) => must((await cov(ui, "b2")).length === 1, "not back"),
  ),
  r("browser", 'Lade den Tab "COV B1" neu.', ["tab_reload"]),
  r("browser", 'Zeig mir den Tab "COV A2".', ["focus_tab", "go_to"]),
  r(
    "browser",
    'Setz ein Lesezeichen für https://example.com/?zephcov=mark mit dem Titel "COV Lesezeichen".',
    ["bookmark_add"],
    null,
    { via: "app" },
  ),
  r("browser", "Do I have a bookmark called COV Lesezeichen?", [
    "bookmarks_search",
    "bookmarks_list",
  ]),
  r("browser", 'Lösche das Lesezeichen "COV Lesezeichen" wieder.', [
    "bookmark_remove",
  ]),
  r(
    "browser",
    "Habe ich in den letzten Tagen example.com besucht? Schau im Verlauf nach.",
    ["history_search"],
  ),
  r("browser", 'Pin the tab "COV B1" to Essentials.', ["tab_essential"]),
  r(
    "browser",
    "Which tabs are open in my browser Zephium?",
    ["tabs_list", "list_all_tabs"],
    null,
    {
      via: "app",
    },
  ),
  r(
    "browser",
    'Lies in Zephium den offenen Tab "COV A1" und sag mir die Überschrift.',
    ["page_read"],
    null,
    { via: "app" },
  ),
  r(
    "browser",
    "Öffne in Zephium https://example.com und klick auf den Link auf der Seite.",
    ["browse_open", "browse_read", "browse_click"],
    null,
    { via: "app" },
  ),
  r(
    "browser",
    'Save https://example.com/?zephcov=lese in my Zephium reading list, title "COV Lese".',
    ["reading_list_add"],
    null,
    { via: "app" },
  ),
];

export const REQUESTS = [...MAIL, ...CALENDAR, ...BROWSER].map((entry, i) => ({
  n: i + 1,
  ...entry,
}));

// -- Ask Zephium ------------------------------------------------------------------

const status = (ui) =>
  inv(ui, "page_assist_status", { space: st.space, tab: null });
const cards = (reply) =>
  (reply?.blocks ?? [])
    .map((b, block) => ({ ...b, block }))
    .filter((b) => b.kind === "tool");

async function askZephium(ui, entry) {
  await inv(ui, "page_assist_new", { space: st.space });
  await nap(500);
  const { id: conversation } = (await status(ui)).conversation;
  await inv(ui, "page_assist_permission", {
    space: st.space,
    conversation,
    mode: "always_ask",
  });
  const sent = await inv(ui, "page_assist_ask", {
    request: {
      space: st.space,
      conversation,
      text: entry.text.replaceAll("<ME>", own()),
      suggestion: null,
      attachments: [],
    },
  });
  must(sent.reply !== null, `refused: ${sent.fault}`);
  const seen = new Set();
  for (const end = Date.now() + 150_000; Date.now() < end; await nap(400)) {
    const reply = (await status(ui)).conversation.messages.find(
      (m) => m.kind === "reply" && m.id === sent.reply,
    );
    if (!reply) continue;
    for (const { block, tool } of cards(reply)) {
      if (tool.state !== "asking" || seen.has(block)) continue;
      seen.add(block);
      const decision =
        entry.may.includes(tool.name) || tool.risk.startsWith("read")
          ? "approve"
          : "deny";
      await inv(ui, "page_assist_decide", {
        conversation,
        reply: reply.id,
        block,
        decision,
      });
    }
    if (["done", "failed", "cancelled"].includes(reply.state)) {
      return {
        state: reply.state,
        // A tab opened or a page read has a line of its own instead of a tool card.
        tools: [
          ...cards(reply).map(({ tool }) => `${tool.name}=${tool.state}`),
          ...reply.blocks
            .filter((b) => b.kind !== "tool" && b.kind !== "text")
            .map((b) => `${b.kind}=done`),
          ...(reply.blocks.every((b) => b.kind === "text")
            ? ["none=done"]
            : []),
        ],
        answer: reply.blocks
          .filter((b) => b.kind === "text")
          .map((b) => b.text)
          .join("\n"),
      };
    }
  }
  await inv(ui, "page_assist_stop", { space: st.space });
  throw new Error("no answer in 150 s");
}

// -- an outside AI app: Claude Code with only Zephium's connections -------------------

const EXE = join(
  process.env.LOCALAPPDATA ?? "",
  "Zephium",
  "zephium-desktop.exe",
);

async function askOutside(ui, entry) {
  const servers = Object.fromEntries(
    ["mail", "calendar", "browser"].map((area) => [
      `zephium-${area}`,
      {
        command: EXE,
        args: [
          "--mcp-bridge",
          "--identity",
          "app.zephium.custom",
          "--app",
          st.app,
          "--area",
          area,
        ],
      },
    ]),
  );
  const config = join(DIR, "ai-coverage-mcp.json");
  writeFileSync(config, JSON.stringify({ mcpServers: servers }));
  const since = Date.now();
  const child = spawn(
    "claude",
    [
      "-p",
      "--model",
      "sonnet",
      "--mcp-config",
      config,
      "--strict-mcp-config",
      "--output-format",
      "json",
      "--allowedTools",
      ...Object.keys(servers).map((s) => `mcp__${s}`),
    ],
    {
      shell: true,
      windowsHide: true,
      cwd: DIR,
      stdio: ["pipe", "pipe", "ignore"],
    },
  );
  let out = "";
  let ended = false;
  child.stdout.on("data", (chunk) => (out += chunk));
  child.on("exit", () => (ended = true));
  child.stdin.end(entry.text.replaceAll("<ME>", own()));
  for (
    const end = Date.now() + 170_000;
    !ended && Date.now() < end;
    await nap(400)
  ) {
    for (const asked of await inv(ui, "mcp_server_approvals")) {
      if (asked.app_label !== Q) continue;
      // Only a look, or a change whose card names the test data.
      const approve =
        asked.risk.startsWith("read") || JSON.stringify(asked).includes(Q);
      await inv(ui, "mcp_server_decide", {
        decision: { id: asked.id, approve },
      });
    }
  }
  if (!ended) child.kill();
  must(ended, "no answer in 170 s");
  const log = (await inv(ui, "mcp_server_activity", { limit: 40 })).filter(
    (a) => a.app_label === Q && Number(a.at) >= since,
  );
  let answer = "";
  try {
    answer = JSON.parse(out).result ?? "";
  } catch {
    /* no answer text: the log decides */
  }
  return {
    state: "done",
    tools: log.map((a) => `${a.tool}=${a.result === "ok" ? "done" : a.result}`),
    answer,
  };
}

// -- the checklist ----------------------------------------------------------------

const DATA = [
  ["Rechnung Januar", "Der Betrag ist 417 Euro."],
  ["Rechnung Februar", "Der Betrag ist 98 Euro."],
  ["Protokoll", "Das Protokoll ist im Anhang.", "Der Hund heisst Kobold."],
  ["Newsletter 1", "News"],
  ["Newsletter 2", "News"],
  ["Werbung", "Nur heute."],
  ["Frage", "Hast du kurz Zeit?"],
  ...[1, 2, 3, 4, 5].map((i) => [`Notiz ${i}`, "Text"]),
];
const TABS = ["a1", "a2", "a3", "b1", "b2"];
// Ask Zephium sees the host and the title of a tab, so every test tab has its own title.
const PORT = 8932;
const pages = createServer((request, answer) => {
  const tab = (
    new URL(request.url, "http://localhost").searchParams.get("zephcov") ?? ""
  )
    .replace(/\W/g, "")
    .toUpperCase();
  answer.setHeader("content-type", "text/html; charset=utf-8");
  answer.end(
    `<!doctype html><title>COV ${tab}</title><h1>Test page ${tab}</h1><p>This page is about garden ${tab}.</p>`,
  );
});

const prepare = [
  {
    name: "prepare: chat, test app, account",
    critical: true,
    timeoutMs: 60_000,
    async run({ ui, note }) {
      const page = await ui.raw();
      let space = null;
      if (!pages.listening) {
        pages.listen(PORT, "127.0.0.1");
        pages.unref();
      }
      page.on("request", (request) => {
        if (space || !request.url().includes("page_assist_")) return;
        try {
          space = JSON.parse(request.postData() ?? "{}").space ?? null;
        } catch {
          /* not JSON */
        }
      });
      for (let i = 0; i < 4 && !space; i++) {
        await inv(ui, "run_command", { id: "browser.settings" });
        await nap(900);
        await inv(ui, "run_command", { id: "browser.ask" });
        await nap(1800);
      }
      must(space, "no Space");
      st.space = space;
      const server = await inv(ui, "mcp_server_state");
      st.enabled ??= server.enabled;
      if (!server.enabled)
        await inv(ui, "mcp_server_set_enabled", { enabled: true });
      st.app ??= (
        await inv(ui, "mcp_server_connect", {
          request: { kind: "other", label: Q },
        })
      ).app_id;
      await inv(ui, "mcp_server_set_rights", {
        request: {
          app_id: st.app,
          mail: "change",
          calendar: "change",
          browse: "change",
          past: "ask",
        },
      });
      const account = (await inv(ui, "mail_accounts")).find(
        (a) => !a.sign_in_failed,
      );
      st.acc ??= account.id;
      st.me ??= account.email;
      save();
      note(`availability ${(await status(ui)).availability}`);
    },
  },
  {
    name: "prepare: 12 own mails and 5 tabs",
    critical: true,
    timeoutMs: 240_000,
    async run({ ui, note }) {
      st.folder =
        (await byName(ui, FOLDER)) ??
        (await inv(ui, "mail_create_folder", {
          account: st.acc,
          parent: null,
          name: FOLDER,
        }));
      save();
      const drafts = await byRole(ui, "drafts");
      const have = new Set(
        (await messages(ui, st.folder)).map((m) => m.subject),
      );
      for (const [subject, text, file] of DATA) {
        if (have.has(`${Q} ${subject}`)) continue;
        const attachments = file
          ? [
              {
                filename: "protokoll.txt",
                content_type: "text/plain",
                data_base64: Buffer.from(file).toString("base64"),
              },
            ]
          : [];
        await inv(ui, "mail_save_draft", {
          account: st.acc,
          draft: {
            to: [{ name: null, email: st.me }],
            cc: [],
            bcc: [],
            subject: `${Q} ${subject}`,
            text,
            html: null,
            attachments,
            in_reply_to: null,
            references: [],
          },
          replaces: null,
        });
      }
      await inv(ui, "mail_sync", { account: st.acc });
      const uids = (await mails(ui, "", drafts)).map((m) => m.uid);
      if (uids.length)
        await inv(ui, "mail_move", {
          account: st.acc,
          folder: drafts,
          uids,
          destination: st.folder,
        });
      const news = (await mails(ui, "Newsletter")).map((m) => m.uid);
      await inv(ui, "mail_set_flags", {
        account: st.acc,
        folder: st.folder,
        uids: news,
        flag: "seen",
        on: false,
      }).catch(() => note("flags not reset"));
      for (const [id] of await cov(ui, "")) await inv(ui, "tabs_close", { id });
      await nap(1000);
      for (const tab of TABS) {
        await inv(ui, "browser_open_url", {
          url: `http://localhost:${PORT}/?zephcov=${tab}`,
          newTab: true,
        });
        await nap(1200);
      }
      const count = (await mails(ui, "")).length;
      note(`${count} mails, ${(await cov(ui, "")).length} tabs`);
      must(count === DATA.length, "wrong number of mails");
    },
  },
];

const requests = REQUESTS.map((entry) => ({
  name: `${String(entry.n).padStart(2, "0")} ${entry.area}${entry.via === "app" ? " (outside app)" : ""}: ${entry.may[0]}`,
  timeoutMs: 200_000,
  async run({ ui, note }) {
    const started = Date.now();
    let passed = false;
    let got = { state: "-", tools: [], answer: "" };
    // Group names are drawn in the browser view only, and an earlier request opened the Calendar.
    if (entry.area === "browser")
      await inv(ui, "run_command", { id: "browser.return" });
    try {
      got = await (entry.via === "app" ? askOutside : askZephium)(ui, entry);
      must(got.state === "done", got.state);
      if (entry.refused && (await entry.refused(ui, got.answer))) {
        passed = true;
        return;
      }
      must(
        got.tools.some(
          (t) => t.endsWith("=done") && entry.may.includes(t.split("=")[0]),
        ),
        "expected tool not used",
      );
      if (entry.check) {
        await nap(1500);
        await entry.check(ui, got.answer);
      }
      passed = true;
    } finally {
      note(
        `${got.tools.join(", ") || "no tool"}; ${Math.round((Date.now() - started) / 1000)} s`,
      );
      st.results[entry.n] = { passed, tools: got.tools };
      save();
    }
  },
}));

const total = {
  name: "at least 57 of 60 worked",
  async run({ note }) {
    const all = Object.entries(st.results);
    const failed = all.filter(([, result]) => !result.passed).map(([n]) => n);
    note(
      `${all.length - failed.length} of ${all.length}; failed: ${failed.join(", ") || "none"}`,
    );
    must(all.length === 60 && failed.length <= 3, "too few");
  },
};

const clean = {
  name: "clean up: only what this list made",
  timeoutMs: 240_000,
  async run({ ui, note }) {
    for (const plan of await inv(ui, "mail_scheduled")) {
      if (JSON.stringify(plan).includes(Q))
        await inv(ui, "mail_cancel_scheduled", { id: plan.id });
    }
    let deleted = 0;
    const kept = [];
    for (const folder of (await folders(ui)).filter((f) => f.selectable)) {
      const mine = folder.path === st.folder || folder.name.startsWith(Q);
      if (
        !mine &&
        ![
          "inbox",
          "drafts",
          "sent",
          "trash",
          "junk",
          "archive",
          "all",
        ].includes(folder.role) &&
        !/snooz/i.test(folder.name)
      )
        continue;
      const found = await messages(ui, folder.path);
      const test = found.filter((m) => m.subject.includes(Q));
      if (test.length) {
        await inv(ui, "mail_delete", {
          account: st.acc,
          folder: folder.path,
          uids: test.map((m) => m.uid),
          permanent: true,
        });
        deleted += test.length;
      }
      if (mine && test.length === found.length)
        await inv(ui, "mail_delete_folder", {
          account: st.acc,
          path: folder.path,
          withSubfolders: false,
        });
      else if (mine) kept.push(folder.path);
    }
    await inv(ui, "calendar_sync"); // a changed date is only known by its new version after a sync
    const dates = await events(ui, Q);
    for (const [uid, calendar] of new Map(
      dates.map((o) => [o.uid, o.calendar_id]),
    )) {
      await inv(ui, "calendar_delete_event", { calendar, uid });
    }
    for (const [id] of await cov(ui, "")) {
      await inv(ui, "tabs_set_essential", {
        id,
        essential: false,
        before: null,
      });
      await nap(500);
      await inv(ui, "tabs_close", { id });
    }
    await nap(1000);
    if (st.app) await inv(ui, "mcp_server_disconnect", { appId: st.app });
    if (st.enabled === false)
      await inv(ui, "mcp_server_set_enabled", { enabled: false });
    delete st.app;
    save();
    note(
      `mails ${deleted}, folders kept ${kept.length}, events ${dates.length}, tabs left ${(await cov(ui, "")).length}`,
    );
  },
};

export const checks = [...prepare, ...requests, total, clean];
