import { entryOf, isApp, mailNotice, providerName, type AskRequest } from "$domain/ai";
import {
  commands,
  type AssistSessionStateV1,
  type MailRefV1,
  type PageAssistAttachV1,
  type PageAssistChangedV1,
  type PageAssistCiteV1,
  type PageAssistCompactV1,
  type PageAssistContextV1,
  type PageAssistDecisionV1,
  type PageAssistFaultV1,
  type PageAssistPastV1,
  type PageAssistPermissionV1,
  type PageAssistPickV1,
  type PageAssistStatusV1,
  type PageAssistSuggestionV1,
  type PageAssistTabV1,
  type PageStylesV1,
  type WorkModelProvider,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { getLocale } from "$shared/i18n/runtime";
import { events } from "$shared/ipc/native-events";
import { EMPTY, askedBy, fold, latestReply, open, type Conversation } from "./conversation";
import type { Arrival } from "./markdown";

type MailPreset = AskRequest["preset"];

/** The AI app a Mail ask goes to: Rust's key for the notice and its name to show. */
export type MailApp = { key: WorkModelProvider; name: string };

/** What a Mail ask came to: sent, waiting on the notice for `app`, or refused. */
export type MailAskOutcome =
  { state: "sent" } | { state: "notice"; app: MailApp } | { state: "refused" };

// A catalog id starts with its provider's slug, as `claude-code/sonnet`; only
// used when the catalog cannot be read. A wrong guess fails closed: Rust keeps
// refusing until the notice is accepted for the app it really uses.
const SLUGS: Readonly<Record<string, WorkModelProvider>> = {
  "claude-code": "claude_code",
  antigravity: "antigravity",
  opencode: "open_code",
  compatible: "compatible",
};

/** The interface language by its own name, such as "Deutsch". */
function languageName(): string {
  const locale = getLocale();
  try {
    return new Intl.DisplayNames([locale], { type: "language" }).of(locale) ?? locale;
  } catch {
    return locale;
  }
}

function presetText(preset: MailPreset): string {
  if (preset === "summarize") return m.assist_mail_summarize();
  if (preset === "draft_reply") return m.assist_mail_draft_reply();
  if (preset === "explain") return m.assist_mail_explain();
  if (preset === "extract") return m.assist_mail_extract();
  if (preset === "suggest") return m.assist_mail_suggest();
  if (preset === "sort_label") return m.assist_mail_sort_label();
  if (preset === "find") return m.assist_mail_find();
  return m.assist_mail_translate({ language: languageName() });
}

/** Rust holds the same bound, in UTF-8 bytes; a character is at most four. */
export const MESSAGE_LIMIT = 2048;
/** The latest deltas of a streaming text that still ink in. */
const FRESH = 3;
const MAX_ATTACHMENTS = 6;
const MAX_OTHERS = 3;
/** How many chats keep their page choice; the choice of the oldest goes first. */
const PAGE_CHOICES = 50;

/** A picked element, with the address its page had when it was picked. */
export type Pick = PageAssistPickV1 & { url: string | null };

/** The chat archived last, for its Undo notice (T-792). Memory only. */
export type Archived = { id: string; title: string; serial: number };
/** A message the reader had scrolled to, and how far below the thread's top it stood. */
export type ThreadPlace = { conversation: string; message: number; offset: number };

const quietly = <T>(promise: Promise<T>, fallback: T) => promise.catch(() => fallback);

/** A command call that fails, or cannot be made at all, answers the fallback. */
const attempt = <T>(call: () => Promise<T>, fallback: T) =>
  quietly(Promise.resolve().then(call), fallback);

/** The meter before Rust has answered: nothing used, nothing known. */
const NO_CONTEXT: PageAssistContextV1 = {
  used_tokens: 0,
  limit_tokens: 0,
  estimate: false,
  compacting: false,
  checkpoint: false,
  tainted: false,
};

/**
 * Spaces whose answering panel was taken down, waiting to be closed. Showing
 * Mail, Calendar or Work moves the panel from the tool column to a sheet (and
 * back): the old session ends before the new one starts, and closing at once
 * would stop the running answer (T-1435).
 */
const closing = new Map<string, ReturnType<typeof setTimeout>>();
const CLOSE_LATER_MS = 3_000;

/**
 * The panel's view of a Space's conversation. Rust owns it; this follows the
 * Space and the tab in front, takes Rust's snapshot, and folds each event once,
 * in `seq` order. Anything it cannot fold in order sends it back to the
 * snapshot. The composer's own choices (the page chip, the selection, picked
 * elements) live here until they are sent.
 */
export class AssistSession {
  space = $state<string | null>(null);
  tab = $state<string | null>(null);
  status = $state.raw<PageAssistStatusV1 | null>(null);
  conversation = $state.raw<Conversation>(EMPTY);
  /** The first read of this Space has not come back yet. */
  loading = $state(false);
  /** Rust could not be reached. */
  unavailable = $state(false);
  /** The words each streaming text block received last, by `reply:block`. */
  arrivals = $state.raw<Readonly<Record<string, readonly Arrival[]>>>({});
  picks = $state.raw<Pick[]>([]);
  /** The tab an element is being picked on. */
  picking = $state<string | null>(null);
  /** The page chip's choice per chat, by conversation id: "off" once the person took the page off, "on" once they added it back. A chat with no entry takes its page. */
  private pageChoice = $state.raw<Readonly<Record<string, "on" | "off">>>({});
  /** The shown chat's Space is in Work, Mail or Calendar, which has no website in front of it. The panel keeps it in step with the page. */
  inMode = $state(false);
  /** Other tabs of the Space the person attached to the next message. */
  others = $state.raw<string[]>([]);
  selectionOn = $state(false);
  /** Why the last message or pick did not start. */
  notice = $state.raw<PageAssistFaultV1 | null>(null);
  sending = $state(false);
  styles = $state.raw<PageStylesV1 | null>(null);
  past = $state.raw<PageAssistPastV1[] | null>(null);
  /** The Mail preset each conversation was started with, by conversation id.
   *  Memory only: nothing about mail is saved (T-492). */
  mailPresets = $state.raw<Readonly<Record<string, MailPreset>>>({});
  /** The Mail references each Mail preset conversation was started with, in memory only. */
  mailRefs = $state.raw<Readonly<Record<string, readonly MailRefV1[]>>>({});
  /** The profile's open chat tabs, in order, as Rust lists them. */
  tabs = $state.raw<PageAssistTabV1[]>([]);
  /** The chat this Space shows, as Rust reports it ("" when none is open). */
  activeChat = $state("");
  /** The shown chat's permission mode, as Rust reports it. */
  permission = $state<PageAssistPermissionV1>("always_ask");
  /** The shown chat's context meter, as Rust reports it. */
  context = $state.raw<PageAssistContextV1>(NO_CONTEXT);
  /** The shown chat's session lifecycle state, as Rust reports it. */
  sessionState = $state.raw<AssistSessionStateV1>({ state: "ready" });
  /** In-memory bounded message queue (max 5 items). */
  queuedMessages = $state.raw<string[]>([]);
  /** The chat archived last, until its notice goes (T-792). */
  archived = $state.raw<Archived | null>(null);
  /**
   * Where the reader left the thread, so the side panel and Ask in full open
   * it at the same message (T-793); null at its end. Not reactive: a thread
   * reads it once, when it is drawn.
   */
  place: ThreadPlace | null = null;

  /** Why Rust refused the last message, including what the panel answers itself. */
  private refusal: PageAssistFaultV1 | null = null;
  private generation = 0;
  private queue: PageAssistChangedV1[] | null = null;
  private stopListening: (() => void) | null = null;
  private active = false;
  private archiveSerial = 0;

  constructor(readonly profile: string) {}

  get latest() {
    return latestReply(this.conversation);
  }

  /** A reply is working or waiting on the person: Send becomes Stop. */
  get busy(): boolean {
    const latest = this.latest;
    return !!latest && open(latest);
  }

  /** The page in front can go along with a message. */
  get attachable(): boolean {
    return this.status?.availability === "ready" && !!this.status.page;
  }

  /**
   * The person took the page off this chat; it stays off for the whole chat until they add it back.
   * A chat with no choice starts without the page in Work, Mail or Calendar.
   */
  get pageOff(): boolean {
    const choice = this.pageChoice[this.conversation.id];
    return choice === "off" || (choice === undefined && this.inMode);
  }

  get pageAttached(): boolean {
    return this.attachable && !this.pageOff;
  }

  /** A message can be sent at all: a conversation exists and the panel can talk. */
  get talks(): boolean {
    const availability = this.status?.availability;
    return (
      !!this.conversation.id &&
      availability !== "ai_off" &&
      availability !== "private" &&
      availability !== "no_model"
    );
  }

  /** Listening starts before anything is read, so no event falls between. */
  async start() {
    if (this.active) return;
    this.active = true;
    const stop = await events.pageAssistChanged.listen(({ payload }) => this.receive(payload));
    if (!this.active) {
      stop();
      return;
    }
    this.stopListening = stop;
  }

  /** The Space and the tab in front. A new Space starts from its own snapshot. */
  follow(space: string | null, tab: string | null) {
    if (space !== this.space) {
      if (this.space) void quietly(commands.pageAssistClose(this.space), false);
      this.generation++;
      // A panel back on this Space takes the answer over: nothing is closed.
      if (space !== null) {
        clearTimeout(closing.get(space));
        closing.delete(space);
      }
      this.space = space;
      this.tab = tab;
      this.status = null;
      this.conversation = EMPTY;
      this.arrivals = {};
      this.picks = [];
      this.others = [];
      this.picking = null;
      this.styles = null;
      this.past = null;
      this.reset();
      this.queue = null;
      this.unavailable = false;
      this.loading = space !== null;
      if (space !== null) void this.read();
      return;
    }
    if (tab === this.tab) return;
    this.tab = tab;
    this.selectionOn = false;
    this.styles = null;
    if (tab && this.others.includes(tab))
      this.others = this.others.filter((other) => other !== tab);
    void this.read();
  }

  /** Reads what is true now, without losing the conversation. */
  refresh() {
    if (this.space) void this.read();
  }

  private reset() {
    this.selectionOn = false;
    this.notice = null;
  }

  /** True when this read's snapshot was taken; false when it failed or a later read won. */
  private async read(): Promise<boolean> {
    const space = this.space;
    const tab = this.tab;
    if (!space) return false;
    const generation = ++this.generation;
    this.queue ??= [];
    void this.readChats(space, generation);
    let status: PageAssistStatusV1;
    try {
      status = await commands.pageAssistStatus(space, tab);
    } catch {
      if (generation !== this.generation) return false;
      this.unavailable = true;
      this.loading = false;
      this.flush();
      return false;
    }
    if (generation !== this.generation) return false;
    this.unavailable = !status.conversation.id && status.availability === "unavailable";
    this.status = status;
    if (status.conversation.id !== this.conversation.id) {
      this.arrivals = {};
      this.picking = null;
    }
    this.conversation = status.conversation;
    if (!status.selection) this.selectionOn = false;
    this.loading = false;
    this.flush();
    if (status.styled && tab) void this.readStyles();
    return true;
  }

  /**
   * Takes Rust's chat strip and the shown chat's mode and meter. A failed read
   * keeps the last values; a read that a later one overtook changes nothing.
   */
  private async readChats(space: string, generation: number) {
    const view = await attempt(() => commands.pageAssistChats(space), null);
    if (!view || generation !== this.generation || this.space !== space) return;
    this.tabs = view.tabs;
    this.activeChat = view.active;
    this.permission = view.permission;
    this.context = view.context;
  }

  /**
   * The strip belongs to the profile, so every Space takes it. The shown chat's
   * mode follows its own row; a shown chat that is no longer listed (closed
   * from elsewhere) is read again from Rust.
   */
  private applyTabs(tabs: PageAssistTabV1[]) {
    this.tabs = tabs;
    const shown = tabs.find((tab) => tab.id === this.activeChat);
    if (shown) this.permission = shown.permission;
    else if (this.space) void this.readChats(this.space, this.generation);
  }

  private flush() {
    const queued = this.queue ?? [];
    this.queue = null;
    for (const event of queued) this.receive(event);
  }

  private receive(event: PageAssistChangedV1) {
    const kind = event.kind;
    // The strip and the meter are snapshots, not folds: they carry reply 0 and
    // seq 0, so they are applied as they come and never join the ordered fold.
    if (kind.type === "tabs") {
      this.applyTabs(kind.tabs);
      return;
    }
    if (kind.type === "context") {
      if (event.conversation === this.conversation.id) this.context = kind.context;
      return;
    }
    if (kind.type === "session_state") {
      if (event.conversation === this.conversation.id) this.sessionState = kind.state;
      return;
    }
    // A chat shown in two Spaces follows the events of either one.
    if (event.space !== this.space && event.conversation !== this.conversation.id) return;
    if (this.queue) {
      this.queue.push(event);
      return;
    }
    const before = this.conversation;
    const next = fold(before, event);
    if (next === "reload") {
      this.refresh();
      return;
    }
    if (!next) return;
    this.conversation = next;
    this.track(before, event);
    if (
      kind.type === "block" &&
      kind.value.kind === "style" &&
      kind.value.style.state === "applied"
    )
      void this.readStyles();
  }

  /** Keeps the last few deltas of each streaming block, so their words can ink in. */
  private track(before: Conversation, event: PageAssistChangedV1) {
    const kind = event.kind;
    if (kind.type === "text") {
      const reply = before.messages.find((message) => message.id === event.reply);
      const block = reply?.kind === "reply" ? reply.blocks[kind.block] : undefined;
      const at = block?.kind === "text" ? block.text.length : 0;
      const key = `${event.reply}:${kind.block}`;
      const known = this.arrivals[key] ?? [];
      this.arrivals = {
        ...this.arrivals,
        [key]: [...known, { at, length: kind.delta.length }].slice(-FRESH),
      };
    } else if (kind.type === "done" || kind.type === "failed" || kind.type === "cancelled") {
      const prefix = `${event.reply}:`;
      if (Object.keys(this.arrivals).some((key) => key.startsWith(prefix)))
        this.arrivals = Object.fromEntries(
          Object.entries(this.arrivals).filter(([key]) => !key.startsWith(prefix)),
        );
    }
  }

  private attachments(): PageAssistAttachV1[] {
    const tab = this.tab;
    const out: PageAssistAttachV1[] = [];
    if (tab && this.pageAttached) out.push({ kind: "page", tab });
    for (const other of this.others) if (other !== tab) out.push({ kind: "page", tab: other });
    if (tab && this.selectionOn && this.status?.selection) out.push({ kind: "selection", tab });
    for (const pick of this.picks) out.push({ kind: "element", tab: pick.tab, pick: pick.pick });
    return out.slice(0, MAX_ATTACHMENTS);
  }

  /** True when Rust admitted the message; what it says arrives as events. */
  async ask(text: string, suggestion: PageAssistSuggestionV1 | null = null): Promise<boolean> {
    const words = text.trim().slice(0, MESSAGE_LIMIT);
    const space = this.space;
    if (!space || (!words && !suggestion) || !this.talks || this.sending) return false;
    if (this.sessionState.state === "working") {
      return words ? this.enqueueMessage(words) : false;
    }
    if (this.busy) return false;
    return this.send(space, words, suggestion, this.attachments(), true);
  }

  /** Sends the message a reply answered again, with the pages it had. */
  async retry(reply: number): Promise<boolean> {
    const space = this.space;
    const asked = askedBy(this.conversation, reply);
    if (!space || !asked || this.busy || this.sending) return false;
    const attachments = asked.attachments.flatMap<PageAssistAttachV1>((attachment) =>
      attachment.kind === "page"
        ? [{ kind: "page", tab: attachment.tab }]
        : attachment.kind === "selection"
          ? [{ kind: "selection", tab: attachment.tab }]
          : [],
    );
    return this.send(space, asked.text, asked.suggestion, attachments, false);
  }

  /**
   * Sends a Mail preset with the mail it names. Only typed ids go: Rust reads
   * the mail, cuts it and asks for the notice itself. A conversation that
   * already holds messages is left alone and a new one starts, so an earlier
   * chat keeps its tools and its saved history (a conversation that held mail
   * runs without tools and is never saved).
   */
  async askMail(request: AskRequest): Promise<MailAskOutcome> {
    const space = this.space;
    if (!space || this.sending || !this.talks) return { state: "refused" };
    if (this.conversation.messages.length) {
      if (!(await quietly(commands.pageAssistNew(space), false))) {
        this.notice = { reason: "unavailable" };
        return { state: "refused" };
      }
      let fresh = false;
      for (let tries = 0; !fresh && tries < 3 && this.space === space; tries++)
        fresh = await this.read();
      if (!fresh || this.space !== space || this.conversation.messages.length || !this.talks)
        return { state: "refused" };
    }
    const conversation = this.conversation.id;
    const attachment: PageAssistAttachV1 = {
      kind: "mail",
      scope: request.mail.scope,
      refs: request.mail.refs.map(({ account, folder, uid }) => ({ account, folder, uid })),
    };
    if (await this.send(space, presetText(request.preset), null, [attachment], false)) {
      this.mailPresets = { ...this.mailPresets, [conversation]: request.preset };
      this.mailRefs = { ...this.mailRefs, [conversation]: attachment.refs };
      return { state: "sent" };
    }
    if (this.refusal?.reason !== "mail_notice_required") return { state: "refused" };
    const app = await this.mailApp();
    if (this.space !== space) return { state: "refused" };
    // Without a known app there is nothing to ask about: the fault is shown.
    if (!app) {
      this.notice = this.refusal;
      return { state: "refused" };
    }
    mailNotice.refused(app.key);
    return { state: "notice", app };
  }

  /** The AI app the panel's model comes from, as Rust keys the Mail notice. */
  async mailApp(): Promise<MailApp | null> {
    const model = this.status?.model;
    if (!model) return null;
    const models = await quietly(
      Promise.resolve().then(() => commands.workModels(this.profile)),
      null,
    );
    const key = entryOf(models, model.id)?.model.provider ?? SLUGS[model.id.split("/")[0] ?? ""];
    if (!key) return null;
    return { key, name: isApp(key) ? providerName(key) : model.name };
  }

  /**
   * The whole context window of a model, from the model list the frame already
   * reads (`WorkModelEntry.context_window`); 0 when the model or its window is unknown.
   */
  async modelWindow(id: string | null): Promise<number> {
    if (!id) return 0;
    const models = await quietly(
      Promise.resolve().then(() => commands.workModels(this.profile)),
      null,
    );
    const tokens = entryOf(models, id)?.context_window ?? 0;
    return Number.isFinite(tokens) && tokens > 0 ? tokens : 0;
  }

  private async send(
    space: string,
    text: string,
    suggestion: PageAssistSuggestionV1 | null,
    attachments: PageAssistAttachV1[],
    composed: boolean,
  ): Promise<boolean> {
    this.sending = true;
    this.notice = null;
    this.refusal = null;
    // What was attached as it was sent; anything chosen meanwhile stays.
    const sent = {
      picks: this.picks,
      others: this.others,
      selectionOn: this.selectionOn,
    };
    try {
      const response = await commands.pageAssistAsk({
        space,
        conversation: this.conversation.id,
        text,
        suggestion,
        attachments,
      });
      if (response.reply === null) {
        this.refusal = response.fault ?? { reason: "unavailable" };
        // The Mail notice card answers this one; the panel shows it instead of a note.
        if (this.refusal.reason !== "mail_notice_required") this.notice = this.refusal;
        if (response.fault?.reason === "invalid") this.refresh();
        return false;
      }
      if (composed) {
        this.picks = this.picks.filter((pick) => !sent.picks.includes(pick));
        this.others = this.others.filter((tab) => !sent.others.includes(tab));
        if (this.selectionOn === sent.selectionOn) this.selectionOn = false;
      }
      return true;
    } catch {
      this.notice = { reason: "unavailable" };
      return false;
    } finally {
      this.sending = false;
    }
  }

  stop() {
    if (this.space) void quietly(commands.pageAssistStop(this.space), false);
  }

  /** Brings the cite's page forward when it is behind, then its words into view. */
  async cite(reply: number, cite: PageAssistCiteV1, active: string | null): Promise<boolean> {
    const id = this.conversation.id;
    if (!id) return false;
    if (cite.tab !== active) await quietly(commands.tabsActivate(cite.tab), null);
    return quietly(commands.pageAssistCite(id, reply, cite.n), false);
  }

  focus(reply: number, block: number, n: number | null) {
    const id = this.conversation.id;
    if (id) void quietly(commands.pageAssistFocus(id, reply, block, n), false);
  }

  async decide(reply: number, block: number, decision: PageAssistDecisionV1): Promise<boolean> {
    const id = this.conversation.id;
    return id ? quietly(commands.pageAssistDecide(id, reply, block, decision), false) : false;
  }

  resume(reply: number) {
    const id = this.conversation.id;
    if (id) void quietly(commands.pageAssistResume(id, reply), false);
  }

  /** The new Work's id once it started; the block itself follows by events. */
  async continueWork(reply: number, block: number): Promise<string | null> {
    const id = this.conversation.id;
    if (!id) return null;
    const result = await quietly(commands.pageAssistContinue(id, reply, block), {
      work: null,
      fault: { reason: "unavailable" } as const,
    });
    return result.work;
  }

  /** The person points at a part of the page; it joins the next message. */
  async pick(url: string | null): Promise<void> {
    const space = this.space;
    const tab = this.tab;
    if (!space || !tab || this.picking || !this.status?.can_pick) return;
    this.picking = tab;
    this.notice = null;
    const result = await quietly(commands.pageAssistPick(space, tab), {
      pick: null,
      fault: { reason: "unavailable" } as const,
    });
    if (this.picking !== tab || this.space !== space) return;
    this.picking = null;
    if (result.pick) {
      const pick = { ...result.pick, url };
      this.picks = [...this.picks.filter((known) => known.pick !== pick.pick), pick].slice(
        -(MAX_ATTACHMENTS - 2),
      );
    } else if (result.fault) this.notice = result.fault;
  }

  cancelPick() {
    const tab = this.picking;
    if (!tab) return;
    this.picking = null;
    void quietly(commands.pageAssistPickCancel(tab), false);
  }

  detach(pick: Pick) {
    this.picks = this.picks.filter((known) => known !== pick);
    void quietly(commands.pageAssistDetach(pick.tab, pick.pick), false);
  }

  /** The person took the page chip off the shown chat; it stays off until they add it back. */
  leavePageOut() {
    this.setPageChoice("off");
  }

  /** The person added the page to the shown chat again. */
  includePage() {
    this.setPageChoice("on");
  }

  /** Records the choice for the shown chat, moving it to the newest; the oldest choices go past PAGE_CHOICES. */
  private setPageChoice(choice: "on" | "off") {
    const id = this.conversation.id;
    const others = Object.entries(this.pageChoice).filter(([key]) => key !== id);
    const kept: [string, "on" | "off"][] = [...others, [id, choice]];
    this.pageChoice = Object.fromEntries(kept.slice(-PAGE_CHOICES));
  }

  /** Another of the Space's tabs goes along with the next message; the one in front is the page chip. */
  attachTab(tab: string) {
    if (tab === this.tab) this.includePage();
    else if (!this.others.includes(tab)) this.others = [...this.others, tab].slice(-MAX_OTHERS);
  }

  detachTab(tab: string) {
    this.others = this.others.filter((other) => other !== tab);
  }

  /** Picks on a page that navigated or closed went with it, as did closed tabs. */
  forget(urlOf: (tab: string) => string | null | undefined) {
    const kept = this.picks.filter((pick) => urlOf(pick.tab) === pick.url);
    if (kept.length !== this.picks.length) this.picks = kept;
    const open = this.others.filter((tab) => urlOf(tab) !== undefined);
    if (open.length !== this.others.length) this.others = open;
  }

  /** Starts a chat next to the shown one, which stays open as a tab. */
  async newConversation() {
    if (!this.space || this.conversation.messages.length === 0) return;
    if (await quietly(commands.pageAssistNew(this.space), false)) this.refresh();
  }

  /** Runs a chat-tab command for this Space, then resyncs from Rust; a refusal shows as unavailable. */
  private async chatAction(run: (space: string) => Promise<boolean>): Promise<boolean> {
    const space = this.space;
    if (!space) return false;
    const done = await attempt(() => run(space), false);
    if (!done) this.notice = { reason: "unavailable" };
    this.refresh();
    return done;
  }

  /** Shows one of the open chats in this Space. */
  selectTab(id: string): Promise<boolean> {
    return this.chatAction((space) => commands.pageAssistTabSelect(space, id));
  }

  /** Closes a chat tab; the chat stays in history and can be opened again. */
  closeTab(id: string): Promise<boolean> {
    return this.chatAction((space) => commands.pageAssistTabClose(space, id));
  }

  /**
   * Sets the shown chat's mode. Rust decides: the mode shown changes only after
   * its yes, so a refusal leaves the previous mode in place.
   */
  async setPermission(mode: PageAssistPermissionV1): Promise<boolean> {
    const space = this.space;
    const conversation = this.conversation.id;
    if (!space || !conversation) return false;
    const done = await this.chatAction(() =>
      commands.pageAssistPermission(space, conversation, mode),
    );
    if (done) this.permission = mode;
    return done;
  }

  /** Compacts the shown chat now and returns Rust's answer; the meter follows Rust. */
  async compact(): Promise<PageAssistCompactV1> {
    const space = this.space;
    const conversation = this.conversation.id;
    if (!space || !conversation) return { ok: false, fault: { reason: "invalid" } };
    const answer = await attempt(() => commands.pageAssistCompact(space, conversation), {
      ok: false,
      fault: { reason: "unavailable" } as const,
    });
    this.refresh();
    return answer;
  }

  /**
   * Reads the profile's saved conversations. A read that fails keeps the last
   * list (only the very first one falls back to empty), and an answer for a
   * Space that is no longer the one in front is dropped.
   */
  async history() {
    const space = this.space;
    if (!space) return;
    const view = await quietly(commands.pageAssistHistory(space), null);
    if (space !== this.space) return;
    if (view) this.past = view.conversations;
    else this.past ??= [];
  }

  async openPast(id: string) {
    if (!this.space) return false;
    const opened = await quietly(commands.pageAssistOpen(this.space, id), false);
    if (opened) this.refresh();
    return opened;
  }

  async deletePast(id: string) {
    if (!this.space) return;
    const deleted = await quietly(commands.pageAssistDelete(this.space, id), false);
    if (!deleted) return;
    if (this.past) this.past = this.past.filter((entry) => entry.id !== id);
    if (this.archived?.id === id) this.archived = null;
    if (id === this.conversation.id) this.refresh();
  }

  /**
   * Archives or unarchives a saved chat (T-792). Rust decides: nothing moves
   * until its yes, then the lists are read again and an archived chat leaves
   * them and the chat strip. Archiving shows its Undo notice; a refusal shows
   * as unavailable. True when Rust stored it.
   */
  async archive(id: string, archived: boolean, title = ""): Promise<boolean> {
    const space = this.space;
    if (!space) return false;
    const done = await attempt(() => commands.pageAssistArchive(space, id, archived), false);
    if (space !== this.space) return done;
    if (!done) {
      this.notice = { reason: "unavailable" };
      return false;
    }
    if (archived) this.archived = { id, title, serial: ++this.archiveSerial };
    else if (this.archived?.id === id) this.archived = null;
    // The shown chat may have moved on to its neighbour, and the strip changed.
    this.refresh();
    await this.history();
    return true;
  }

  /** Brings the chat archived last back; its notice goes at once. */
  undoArchive(): Promise<boolean> {
    const last = this.archived;
    if (!last) return Promise.resolve(false);
    this.archived = null;
    return this.archive(last.id, false);
  }

  /** Lets the notice of `serial` go, never a newer one. */
  dismissArchived(serial: number) {
    if (this.archived?.serial === serial) this.archived = null;
  }

  deleteCurrent() {
    if (this.conversation.messages.length) return this.deletePast(this.conversation.id);
  }

  enqueueMessage(text: string): boolean {
    const trimmed = text.trim();
    if (!trimmed || this.queuedMessages.length >= 5) return false;
    this.queuedMessages = [...this.queuedMessages, trimmed];
    return true;
  }

  removeQueuedMessage(index: number) {
    if (index < 0 || index >= this.queuedMessages.length) return;
    this.queuedMessages = this.queuedMessages.filter((_, i) => i !== index);
  }

  async retrySession(): Promise<boolean> {
    this.sessionState = { state: "connecting" };
    this.refresh();
    return true;
  }

  async globalStop(): Promise<boolean> {
    this.queuedMessages = [];
    const ok = await attempt(() => commands.assistGlobalStop(), false);
    if (ok) this.sessionState = { state: "stopped" };
    this.refresh();
    return ok;
  }

  async readStyles() {
    const tab = this.tab;
    if (!tab) return;
    const view = await quietly(commands.pageStyles(tab), null);
    if (view && tab === this.tab) this.styles = view;
  }

  async toggleStyle(id: string, enabled: boolean) {
    const tab = this.tab;
    if (!tab) return;
    const view = await quietly(commands.pageStyleToggle(tab, id, enabled), null);
    if (view && tab === this.tab) this.styles = view;
  }

  async removeStyle(id: string) {
    const tab = this.tab;
    if (!tab) return;
    const view = await quietly(commands.pageStyleRemove(tab, id), null);
    if (view && tab === this.tab) this.styles = view;
  }

  dispose() {
    this.cancelPick();
    const space = this.space;
    if (space) {
      const close = () => {
        closing.delete(space);
        void quietly(commands.pageAssistClose(space), false);
      };
      if (this.busy) {
        clearTimeout(closing.get(space));
        closing.set(space, setTimeout(close, CLOSE_LATER_MS));
      } else close();
    }
    this.active = false;
    this.generation++;
    this.stopListening?.();
    this.stopListening = null;
    this.queue = null;
    this.space = null;
    this.tab = null;
    this.conversation = EMPTY;
    this.status = null;
    this.mailPresets = {};
    this.mailRefs = {};
    this.tabs = [];
    this.activeChat = "";
    this.permission = "always_ask";
    this.context = NO_CONTEXT;
    this.archived = null;
    this.place = null;
  }
}
