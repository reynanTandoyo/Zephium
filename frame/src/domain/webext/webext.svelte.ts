import {
  commands,
  type WebExtensionAccessRequestView,
  type WebExtensionReview,
  type WebExtensionStoreButtonState,
  type WebExtensionView,
} from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";
import { isPasswordManager, isVpnExtension } from "$domain/extensions";
import { IS_WINDOWS } from "$shared/platform";

let available = $state<boolean | null>(null);
let installed = $state<WebExtensionView[]>([]);
let pendingReview = $state<WebExtensionReview | null>(null);
let preparing = $state(false);
let confirming = $state(false);
// The extension just added, until it has started.
let settling = $state<string | null>(null);
let failure = $state<string | null>(null);
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
// The Shell answers each list read with the registry as it was when the read
// ran, so a read that settles late can be older than one already applied.
let listRead = 0;
// Extensions ask for access one request at a time; later ones wait.
let accessQueue = $state<WebExtensionAccessRequestView[]>([]);
let answering = $state(false);
let accessFailure = $state<string | null>(null);
// An installed extension whose in-page Remove button was clicked; the browser's
// own remove control asks to confirm.
let removalAsked = $state<string | null>(null);
let removalTimer: ReturnType<typeof setTimeout> | undefined;
// An extension whose Remove… was chosen from its toolbar button; its row on
// the Extensions page asks to confirm.
let removalRequested = $state<string | null>(null);

export const isAvailable = () => available === true;
export const list = () => installed;
export const review = () => pendingReview;
export const isPreparing = () => preparing;
export const isConfirming = () => confirming;
export const isInstalling = () => preparing || confirming || settling !== null;
export const error = () => failure;
export const accessRequest = () => accessQueue[0] ?? null;
export const isAnswering = () => answering;
export const accessError = () => accessFailure;
export const named = (id: string) => installed.find((extension) => extension.id === id) ?? null;
export const byInstall = (install: string) =>
  installed.find((extension) => extension.install_id === install) ?? null;
/** Buttons the address field has room for beside the tray. */
export const MAX_PINNED = 3;
export const pinnedCount = () =>
  installed.filter((extension) => extension.pinned && extension.enabled).length;
export const isRemovalAsked = (id: string) => removalAsked === id;
export const settleRemovalAsk = () => (removalAsked = null);
export const requestRemoval = (id: string) => (removalRequested = id);
export const isRemovalRequested = (id: string) => removalRequested === id;
export const settleRemovalRequest = () => (removalRequested = null);

/** What the store's in-page button shows on the listing `extensionId` in
 * `tabId`; native shows it only on that listing in front. */
export function showStoreButton(
  tabId: string,
  extensionId: string,
  label: (state: WebExtensionStoreButtonState) => string,
): void {
  const state: WebExtensionStoreButtonState =
    named(extensionId) !== null ? "remove" : isInstalling() ? "adding" : "add";
  void commands.webExtensionStoreButton(tabId, extensionId, state, label(state));
}

/** A click on the in-page button starts the same review as the address
 * field's, or asks to confirm removal in the browser's own controls. */
export function listenForStoreClicks(): Promise<() => void> {
  return events.webExtensionStoreClicked.listen(({ payload }) => {
    if (named(payload.extension_id) === null) {
      void prepare(payload.tab_id);
      return;
    }
    removalAsked = payload.extension_id;
    clearTimeout(removalTimer);
    removalTimer = setTimeout(() => (removalAsked = null), 3000);
  });
}

export function listenForAccess(): Promise<() => void> {
  return events.webExtensionAccessRequested.listen((event) => {
    accessQueue = [...accessQueue, event.payload];
    if (named(event.payload.extension_id) === null) void refresh();
  });
}

export async function answerAccess(allowed: boolean): Promise<void> {
  const current = accessQueue[0];
  if (current === undefined || answering) return;
  answering = true;
  accessFailure = null;
  try {
    const result = await commands.webExtensionAnswerAccess(current, allowed);
    if (result.status === "ok") accessQueue = accessQueue.slice(1);
    else accessFailure = result.error;
  } catch (error) {
    accessFailure = String(error);
  } finally {
    answering = false;
  }
}

const PIN_MIGRATION_KEY = "zephium.webext.password-managers-pinned";
const VPN_PIN_MIGRATION_KEY = "zephium.webext.vpn-pinned";

function pinInstalledBy(key: string, match: (id: string) => boolean): void {
  try {
    if (localStorage.getItem(key) !== null) return;
    localStorage.setItem(key, "1");
  } catch {
    return;
  }
  for (const extension of installed) {
    if (extension.enabled && !extension.pinned && match(extension.id)) {
      void setPinned(extension.id, true);
    }
  }
}

// Password managers and VPN extensions installed before they were pinned on
// install get their button once. The flag is set first and a storage that
// cannot hold it skips the step, so a person who unpins later is never pinned again.
function pinInstalledPasswordManagers(): void {
  pinInstalledBy(PIN_MIGRATION_KEY, isPasswordManager);
  pinInstalledBy(VPN_PIN_MIGRATION_KEY, isVpnExtension);
}

export async function refresh(): Promise<void> {
  // Only the newest read may publish, whole: a slower, older answer must not
  // replace a newer list or restart its follow-up from stale rows.
  const read = ++listRead;
  const result = await commands.webExtensionList();
  if (read !== listRead) return;
  if (result.status === "ok") {
    available = true;
    installed = result.data;
    pinInstalledPasswordManagers();
    if (settling !== null && named(settling)?.state !== "starting") settling = null;
    // Extensions start in the background after a change; follow them until
    // every one has settled.
    clearTimeout(refreshTimer);
    if (installed.some((extension) => extension.state === "starting")) {
      refreshTimer = setTimeout(() => void refresh(), 600);
    }
    await readSavedChoice();
  } else {
    settling = null;
    if (available === null) available = false;
  }
}

type Reviewed =
  { status: "ok"; data: WebExtensionReview | null } | { status: "error"; error: string };

// Every way of installing ends in the same review; one runs at a time.
async function reviewing(request: () => Promise<Reviewed>): Promise<void> {
  if (preparing) return;
  preparing = true;
  failure = null;
  const result = await request();
  preparing = false;
  if (result.status === "ok") {
    pendingReview = result.data;
    failure = null;
  } else failure = result.error;
}

export const prepare = (tabId: string) => reviewing(() => commands.webExtensionPrepare(tabId));
export const chooseFile = (folder: boolean) =>
  reviewing(() => commands.webExtensionChooseFile(folder));
const prepareFile = (path: string) => reviewing(() => commands.webExtensionPrepareFile(path));
export const reviewUpdate = (id: string) => reviewing(() => commands.webExtensionReviewUpdate(id));

export function listenForDrops(accept: () => boolean = () => true): Promise<() => void> {
  return events.webExtensionDropped.listen((event) => {
    if (accept()) void prepareFile(event.payload);
  });
}

export async function confirm(reviewId: string): Promise<void> {
  const current = pendingReview;
  if (current === null || current.review_id !== reviewId || confirming) return;
  confirming = true;
  const result = await commands.webExtensionConfirm(current.id, current.review_id);
  confirming = false;
  if (result.status === "ok") {
    if (pendingReview?.review_id === current.review_id) {
      pendingReview = null;
      failure = null;
    }
    settling = current.id;
    await refresh();
    // A password manager or VPN extension just added is pinned once, so its
    // button sits in the sidebar spot at once. Only this install event pins:
    // the pin is the native flag, so unpinning later is kept and nothing pins it again.
    if (
      !current.update &&
      (isPasswordManager(current.id) || isVpnExtension(current.id)) &&
      named(current.id) !== null
    ) {
      await setPinned(current.id, true);
    }
  } else if (pendingReview?.review_id === current.review_id) {
    failure = result.error;
  }
}

export function cancel(reviewId: string): void {
  if (pendingReview?.review_id !== reviewId || confirming) return;
  pendingReview = null;
  failure = null;
  void commands.webExtensionCancel(reviewId);
}

export async function setEnabled(id: string, enabled: boolean): Promise<void> {
  const result = await commands.webExtensionSetEnabled(id, enabled);
  failure = result.status === "ok" ? null : result.error;
  await refresh();
}

export async function setPinned(id: string, pinned: boolean): Promise<void> {
  if (pinned && pinnedCount() >= MAX_PINNED) return;
  installed = installed.map((extension) =>
    extension.id === id ? { ...extension, pinned } : extension,
  );
  const result = await commands.webExtensionSetPinned(id, pinned);
  if (result.status !== "ok") {
    failure = result.error;
    await refresh();
  }
}

/** Hides or shows the extension's sidebar button; the extension stays on. */
export async function setHidden(id: string, hidden: boolean): Promise<void> {
  installed = installed.map((extension) =>
    extension.id === id ? { ...extension, hidden } : extension,
  );
  const result = await commands.webExtensionSetHidden(id, hidden);
  if (result.status !== "ok") {
    failure = result.error;
    await refresh();
  }
}

export async function setAccess(id: string, mode: string, sites: string[] = []): Promise<void> {
  const result = await commands.webExtensionSetAccess(id, mode, sites);
  failure = result.status === "ok" ? null : result.error;
  await refresh();
}

// Which password manager acts on each site (T-484). The desktop keeps the saved
// choice and checks every change. This copy is what the interface shows, and
// each change sends the whole choice. Nothing is written until the saved choice
// has been loaded into this copy, so a change cannot overwrite a saved choice
// this module does not know about.
const UNAVAILABLE = "Extensions are unavailable in this build.";
export const MAX_CHOICE_SITES = 64;

let choiceLoaded = $state(false);
let choiceDefault = $state<string | null>(null);
let choiceSites = $state<Record<string, string>>({});
let choiceUnavailable = $state(false);
let choiceFault = $state<string | null>(null);

/** The installed password managers, the only ones a choice can name. */
export const managerChoices = () =>
  installed.filter((extension) => isPasswordManager(extension.id));
/** False off Windows, and once the desktop says extensions are unavailable. */
export const managerChoiceAvailable = () => IS_WINDOWS && !choiceUnavailable;
export const defaultManager = () => choiceDefault;
export const choiceError = () => choiceFault;
export const canonicalHost = (host: string) => host.trim().toLowerCase();
/** The manager that acts on a host, or `null` for no preference. */
export const preferredFor = (host: string): string | null =>
  choiceSites[canonicalHost(host)] ?? null;
/** Every site with a preference, for the Settings list. */
export const preferredSites = (): Record<string, string> => ({ ...choiceSites });

/** Loads the choice the desktop saved; changes are written only after this. */
export function loadManagerChoice(choice: {
  default: string | null;
  sites: Record<string, string>;
}) {
  choiceDefault = choice.default;
  choiceSites = { ...choice.sites };
  choiceLoaded = true;
}

let choiceRead: Promise<void> | null = null;

// Reads the saved choice once, on the first refresh that finds it unloaded
// (T-616). A read that fails leaves it unloaded, so nothing is written, and the
// next refresh reads again.
function readSavedChoice(): Promise<void> {
  if (choiceLoaded || !IS_WINDOWS || choiceUnavailable) return Promise.resolve();
  choiceRead ??= readChoice().finally(() => (choiceRead = null));
  return choiceRead;
}

async function readChoice(): Promise<void> {
  try {
    const result = await commands.webExtensionManagerPrefs();
    if (result.status === "ok") {
      if (!choiceLoaded) loadManagerChoice(result.data);
    } else if (result.error === UNAVAILABLE) {
      choiceUnavailable = true;
    }
  } catch {
    // Left unloaded: the next refresh reads again.
  }
}

export async function setPreferred(host: string, id: string | null): Promise<void> {
  const key = canonicalHost(host);
  const sites = { ...choiceSites };
  if (id === null) {
    delete sites[key];
  } else {
    if (!(key in sites) && Object.keys(sites).length >= MAX_CHOICE_SITES) {
      choiceFault = "too_many_sites";
      return;
    }
    sites[key] = id;
  }
  await saveChoice(choiceDefault, sites);
}

export const setDefault = (id: string | null) => saveChoice(id, choiceSites);

async function saveChoice(next: string | null, sites: Record<string, string>): Promise<void> {
  if (!choiceLoaded) {
    choiceFault = "not_loaded";
    return;
  }
  const previous = { default: choiceDefault, sites: choiceSites };
  choiceDefault = next;
  choiceSites = sites;
  const result = await commands.webExtensionSetManagerPrefs({
    managers: managerChoices().map((extension) => extension.id),
    default: next,
    sites,
  });
  if (result.status === "ok") {
    choiceFault = null;
    return;
  }
  choiceDefault = previous.default;
  choiceSites = previous.sites;
  choiceUnavailable = result.error === UNAVAILABLE;
  choiceFault = result.error;
}

export async function openOptions(id: string): Promise<void> {
  const result = await commands.webExtensionOpenOptions(id);
  if (result.status !== "ok") failure = result.error;
}

export async function retry(extension: WebExtensionView): Promise<void> {
  const result = await commands.webExtensionRetry(extension.profile_id, extension.install_id);
  failure = result.status === "ok" ? null : result.error;
  await refresh();
}

export async function uninstall(id: string): Promise<void> {
  const result = await commands.webExtensionUninstall(id);
  failure = result.status === "ok" ? null : result.error;
  await refresh();
}
