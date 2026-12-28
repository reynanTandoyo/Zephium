// T-1453: Ask Zephium in long jobs, with a closed panel and over several messages.
//
//   node scripts/fork/live/run.mjs scripts/fork/live/checklists/ask-long.mjs --keep-open
//
// Test data only: 16 own mails in the folder "ZEPH-LONG A", moved to "ZEPH-LONG B".
// Prints counts and verdicts, never a mail, an answer or an address. The only mail that is
// sent goes to the person's own address. The last check removes everything again.
export const name = "Ask Zephium: long jobs, closed panel, memory";

const Q = "ZEPH-LONG";
const [A, B] = [`${Q} A`, `${Q} B`];
const COUNT = 16;
const st = {};
const nap = (ms) => new Promise((done) => setTimeout(done, ms));
const must = (ok, text) => {
  if (!ok) throw new Error(text);
};
const inv = async (ui, command, args = {}) =>
  (await ui.raw()).evaluate(([c, x]) => window.__TAURI_INTERNALS__.invoke(c, x), [command, args]);

const folders = (ui) => inv(ui, "mail_folders", { account: st.acc });
const byName = async (ui, wanted) => (await folders(ui)).find((f) => f.name === wanted)?.path;
const testMails = async (ui, folder) =>
  (
    await inv(ui, "mail_messages", {
      account: st.acc,
      folder,
      page: { before_uid: null, limit: 100 },
    })
  ).messages.filter((m) => m.subject.includes(Q));

const status = (ui) => inv(ui, "page_assist_status", { space: st.space, tab: null });
const replyOf = async (ui, id) =>
  (await status(ui)).conversation.messages.find((m) => m.kind === "reply" && m.id === id);
const cards = (reply) =>
  (reply?.blocks ?? []).map((b, block) => ({ ...b, block })).filter((b) => b.kind === "tool");
const texts = (reply) => (reply?.blocks ?? []).filter((b) => b.kind === "text").map((b) => b.text);
const OVER = ["done", "failed", "cancelled"];

async function newChat(ui) {
  await inv(ui, "page_assist_new", { space: st.space });
  await nap(500);
  st.chat = (await status(ui)).conversation.id;
  await inv(ui, "page_assist_permission", {
    space: st.space,
    conversation: st.chat,
    mode: "always_ask",
  });
}

async function ask(ui, text) {
  const sent = await inv(ui, "page_assist_ask", {
    request: { space: st.space, conversation: st.chat, text, suggestion: null, attachments: [] },
  });
  must(sent.reply !== null, `refused: ${sent.fault}`);
  return sent.reply;
}

const decide = (ui, reply, block, decision) =>
  inv(ui, "page_assist_decide", { conversation: st.chat, reply, block, decision });

/** Answers the cards of `reply` until it ends or `until` says so. Yes only for a look or `may`. */
async function follow(ui, reply, { may = [], limitMs = 150_000, until = () => false } = {}) {
  let asked = 0;
  const seen = new Set();
  for (const end = Date.now() + limitMs; Date.now() < end; await nap(300)) {
    const now = await replyOf(ui, reply);
    if (!now) continue;
    if (OVER.includes(now.state) || until(now)) return { now, asked };
    for (const { block, tool } of cards(now)) {
      if (tool.state !== "asking" || seen.has(block)) continue;
      seen.add(block);
      asked++;
      const yes = may.includes(tool.name) || tool.risk.startsWith("read");
      await decide(ui, reply, block, yes ? "approve" : "deny");
    }
  }
  await inv(ui, "page_assist_stop", { space: st.space });
  throw new Error(`no end in ${limitMs / 1000} s, ${asked} questions`);
}

const looks = (log, since, tool) =>
  log.lines(since).filter((l) => l.includes(` tool name=${tool} `) && l.includes("ok=true")).length;

const panel = async (ui) =>
  (await ui.raw()).evaluate(() => Boolean(document.querySelector('[data-tool="ai"]')));
async function show(ui, open) {
  for (let i = 0; i < 4 && (await panel(ui)) !== open; i++) {
    await inv(ui, "run_command", { id: "tool.ai" });
    await nap(1200);
  }
  must((await panel(ui)) === open, `panel not ${open ? "open" : "closed"}`);
}
/** The dot on the tools button and the place of the button. */
const dot = async (ui) =>
  (await ui.raw()).evaluate(() => {
    const button = document.querySelector(".shelf .case");
    const mark = button?.querySelector("[data-ask]");
    const box = button?.getBoundingClientRect();
    return { state: mark?.getAttribute("data-ask") ?? null, box: box && [box.x, box.y, box.width, box.height].join() };
  });
async function waitDot(ui, wanted, limitMs = 60_000) {
  for (const end = Date.now() + limitMs; Date.now() < end; await nap(150)) {
    if ((await dot(ui)).state === wanted) return;
  }
  throw new Error(`dot is ${(await dot(ui)).state}, not ${wanted}`);
}

export const checks = [
  {
    name: "prepare: chat, account, 16 own mails in a test folder",
    critical: true,
    timeoutMs: 240_000,
    async run({ ui, note }) {
      const page = await ui.raw();
      page.on("request", (request) => {
        if (st.space || !request.url().includes("page_assist_")) return;
        try {
          st.space = JSON.parse(request.postData() ?? "{}").space ?? null;
        } catch {
          /* not JSON */
        }
      });
      for (let i = 0; i < 4 && !st.space; i++) {
        await inv(ui, "run_command", { id: "browser.settings" });
        await nap(900);
        await inv(ui, "run_command", { id: "browser.return" });
        await nap(900);
        await inv(ui, "run_command", { id: "tool.ai" });
        await nap(1800);
      }
      must(st.space, "no Space");
      const account = (await inv(ui, "mail_accounts")).find((a) => !a.sign_in_failed);
      st.acc = account.id;
      st.me = account.email;
      for (const folder of [A, B]) {
        if (!(await byName(ui, folder)))
          await inv(ui, "mail_create_folder", { account: st.acc, parent: null, name: folder });
      }
      st.a = await byName(ui, A);
      st.b = await byName(ui, B);
      const drafts = (await folders(ui)).find((f) => f.role === "drafts").path;
      const have = (await testMails(ui, st.a)).length + (await testMails(ui, st.b)).length;
      for (let i = have + 1; i <= COUNT; i++) {
        await inv(ui, "mail_save_draft", {
          account: st.acc,
          draft: {
            to: [{ name: null, email: st.me }],
            cc: [],
            bcc: [],
            subject: `${Q} ${i}`,
            text: "Test",
            html: null,
            attachments: [],
            in_reply_to: null,
            references: [],
          },
          replaces: null,
        });
      }
      await inv(ui, "mail_sync", { account: st.acc });
      const uids = (await testMails(ui, drafts)).map((m) => m.uid);
      if (uids.length)
        await inv(ui, "mail_move", { account: st.acc, folder: drafts, uids, destination: st.a });
      const all = await testMails(ui, st.a);
      await inv(ui, "mail_set_flags", {
        account: st.acc,
        folder: st.a,
        uids: all.map((m) => m.uid),
        flag: "seen",
        on: true,
      });
      note(`${all.length} test mails`);
      must(all.length === COUNT, "wrong number of test mails");
    },
  },
  {
    name: "1 long job: more than 24 parts, every question visible, a last text",
    timeoutMs: 420_000,
    async run({ ui, log, note }) {
      await newChat(ui);
      const since = log.mark();
      const id = await ask(
        ui,
        `Move the mails in my folder "${A}" (account ${st.me}) to "${B}". This is a test of long answers: move exactly one mail per tool call and write one short sentence before each call. Go on until "${A}" is empty, then write "finished".`,
      );
      const { now, asked } = await follow(ui, id, { may: ["mail_move"], limitMs: 400_000 });
      const left = (await testMails(ui, st.a)).length;
      note(`${now.blocks.length} parts, ${asked} questions, ${left} left, ${now.state}`);
      must(now.state === "done", now.state);
      must(now.blocks.length > 24, "not a long answer");
      must(now.blocks.at(-1).kind === "text", "no last text");
      must(left === 0, "job not finished");
      log.absent(/block refused/, { since });
    },
  },
  {
    name: "2 closed panel: the answer goes on; the dot works, then done, then gone",
    timeoutMs: 240_000,
    async run({ ui, log, note }) {
      await show(ui, true);
      await newChat(ui);
      const id = await ask(ui, `Which mails are in my mail folder "${B}"? Then look into "${A}" too, and compare both.`);
      // The first look at mail asks once: answer it, then close.
      await follow(ui, id, { until: (r) => cards(r).some((c) => c.tool.state === "done") });
      await show(ui, false);
      await waitDot(ui, "running", 5_000).catch(() => note("answer was faster than the dot"));
      const busy = await dot(ui);
      const { now } = await follow(ui, id);
      note(`${now.state}, ${texts(now).join("").length > 0 ? "with text" : "no text"}`);
      must(now.state === "done", now.state);
      await waitDot(ui, "done", 5_000);
      const ready = await dot(ui);
      await show(ui, true);
      await waitDot(ui, null, 5_000);
      await show(ui, false);
      // Closed with a dot and closed without one: the open panel has its own layout.
      const plain = await dot(ui);
      must(plain.state === null, "the dot came back");
      must(plain.box === busy.box && busy.box === ready.box, "the button moved");
      must(!log.lines(log.mark() - 240_000).some((l) => l.includes(`reply=${id} end cancelled`)), "was cancelled");
    },
  },
  {
    name: "3 closed panel: a question waits, a late yes to a mail to myself asks again",
    timeoutMs: 330_000,
    async run({ ui, log, note }) {
      await show(ui, true);
      await newChat(ui);
      const since = log.mark();
      const id = await ask(ui, `Send a mail to myself (${st.me}): subject "${Q} send", text "Test".`);
      const waits = (r) => cards(r).some((c) => c.tool.name === "mail_send" && c.tool.state === "asking");
      const { now } = await follow(ui, id, { until: waits });
      must(waits(now), `no send card: ${now.state}`);
      const { block } = cards(now).find((c) => c.tool.name === "mail_send");
      await show(ui, false);
      await waitDot(ui, "waiting", 5_000);
      await nap(125_000);
      await show(ui, true);
      await decide(ui, id, block, "approve");
      await nap(2_500);
      const again = await replyOf(ui, id);
      must(waits(again), "the late yes did not ask again");
      must(looks(log, since, "mail_send") === 0, "sent on the late yes");
      await decide(ui, id, cards(again).find((c) => c.tool.name === "mail_send" && c.tool.state === "asking").block, "approve");
      const end = await follow(ui, id);
      note(`sent ${looks(log, since, "mail_send")}, ${end.now.state}`);
      must(looks(log, since, "mail_send") === 1, "not sent once");
    },
  },
  {
    name: "4 memory: accounts and folders are looked up once, also after a stop",
    timeoutMs: 300_000,
    async run({ ui, log, note }) {
      await newChat(ui);
      const since = log.mark();
      await follow(ui, await ask(ui, "List my mail accounts and the folders of each account."));
      const first = [looks(log, since, "mail_accounts"), looks(log, since, "mail_folders")];
      const second = log.mark();
      await follow(ui, await ask(ui, `How many mails are in the folder "${B}"? Look inside.`));
      const more = [looks(log, second, "mail_accounts"), looks(log, second, "mail_folders")];
      const stopped = await ask(ui, `Look into "${B}" and "${A}" again, one after the other.`);
      await follow(ui, stopped, { until: (r) => cards(r).some((c) => c.tool.state === "done") });
      await inv(ui, "page_assist_stop", { space: st.space });
      await nap(1_000);
      const third = log.mark();
      await follow(ui, await ask(ui, "You stopped. Please go on."));
      const after = [looks(log, third, "mail_accounts"), looks(log, third, "mail_folders")];
      note(`accounts, folders: first ${first}, second ${more}, after stop ${after}`);
      must(first[1] >= 1, "no folder list at all");
      must([...more, ...after].every((n) => n === 0), "looked up again");
    },
  },
  {
    name: "5 folders: a folder with only read mail is not called empty",
    timeoutMs: 200_000,
    async run({ ui, note }) {
      await newChat(ui);
      const id = await ask(ui, `Which of these two mail folders of ${st.me} is empty: "${A}" or "${B}"? Use only the folder list, do not open them. Answer with the name of the empty one only.`);
      const { now } = await follow(ui, id);
      const answer = texts(now).at(-1) ?? "";
      const [a, b] = [answer.includes(A), answer.includes(B)];
      note(`names A ${a}, B ${b}; looked inside ${cards(now).some((c) => c.tool.name === "mail_list")}`);
      must(a && !b, "wrong folder");
    },
  },
  {
    name: "clean up: only what this list made",
    timeoutMs: 240_000,
    async run({ ui, note }) {
      let deleted = 0;
      const kept = [];
      await inv(ui, "mail_sync", { account: st.acc });
      for (const folder of (await folders(ui)).filter((f) => f.selectable)) {
        const mine = folder.path === st.a || folder.path === st.b;
        if (!mine && !["inbox", "drafts", "sent", "trash", "all"].includes(folder.role)) continue;
        const uids = (await testMails(ui, folder.path)).map((m) => m.uid);
        if (uids.length) {
          await inv(ui, "mail_delete", { account: st.acc, folder: folder.path, uids, permanent: true });
          deleted += uids.length;
        }
        if (!mine) continue;
        const rest = await inv(ui, "mail_messages", {
          account: st.acc,
          folder: folder.path,
          page: { before_uid: null, limit: 5 },
        });
        if (rest.messages.length === 0)
          await inv(ui, "mail_delete_folder", { account: st.acc, path: folder.path, withSubfolders: false });
        else kept.push(folder.name);
      }
      note(`${deleted} test mails deleted, ${kept.length} folders kept`);
      must(kept.length === 0, "a test folder is not empty");
    },
  },
];
