<script lang="ts">
  import { IncognitoIcon, SidebarLeftIcon } from "@hugeicons/core-free-icons";
  import Icon from "$shared/ui/Icon";
  const loadWorkWorkspace = () => import("./WorkWorkspace.svelte");
  // Dynamic like the panel's own path to Notes, so the feature's entry is
  // never a startup request.
  const loadNotesPage = () => import("$features/notes").then((notes) => notes.loadNotesPage());
  // Fork (T-812): Zephium's PDF reader, loaded the first time a PDF shows.
  const loadPdfViewer = () => import("$features/pdf").then((pdf) => pdf.loadPdfViewer());
  import LazyView from "$shared/ui/LazyView";
  import { commands, type TabView } from "$shared/ipc/bindings";
  import { newTabImage } from "$session/newtab-background.svelte";
  import SkyLight from "./SkyLight.svelte";
  import AskSheet from "./AskSheet.svelte";
  import RenderBoundary from "$shared/ui/RenderBoundary";
  import { loadClearSiteData, loadSettings } from "$features/settings";
  import { EssentialTile } from "$features/essentials";
  import { AddressField, SiteDetails, SiteHead, findInPage, qrRequest } from "$features/address";
  import { SidebarPagePermission } from "$features/permissions";
  import { Dock } from "$features/dock";
  import { DownloadPulse, DownloadStatus } from "$features/downloads";
  import { loadMediaPlayer } from "$features/media";
  import { mediaPlayer } from "$domain/media-player";
  import { UpdateNotice } from "$features/updates";
  import { EssentialsRail, loadEssentialEdit } from "$features/essentials";
  import { chooseFromButtonMenu, ExtensionsSection, PinnedExtensions } from "$features/extensions";
  import { loadWebExtensionManager, StoreInstallRail } from "$features/webext";
  import { createScreenshotStore, loadScreenshotOverlay } from "$features/screenshot";
  import { loadPageMenu } from "$features/page-menu";
  import { events as screenshotNativeEvents } from "$shared/ipc/native-events";
  import type {
    PageMenuV1,
    ScreenshotModeView,
    ScreenshotSaveOutcomeView,
  } from "$shared/ipc/bindings";
  import { sidebarTree } from "$features/tabs";
  import { SidebarBody } from "$features/tabs";
  import { TabList, loadTabMenu } from "$features/tabs";
  import { TabRail } from "$features/tabs";
  import { loadNavigationError, loadTabCapacityState } from "$features/tabs";
  import { selectionGlide } from "$features/tabs";
  import * as tabDrag from "$session/tab-drag.svelte";
  import { adoptTranslation } from "$session/translate.svelte";
  import { requestTab } from "$session/work-tab.svelte";
  import {
    expanded as sidebarWidth,
    expandBriefly,
    toggleMode,
  } from "$session/sidebar-mode.svelte";
  import IconButton from "$shared/ui/IconButton";
  import { uiCommands as ui } from "$domain/ui-commands";
  import { untrack, type Component, type Snippet } from "svelte";
  import { clearRequest } from "$domain/site-data";
  import { BlockerShield, HidingBar, hideElements, toggleSiteProtection } from "$features/blocker";

  import { onDestroy, onMount, tick } from "svelte";
  import Button from "$shared/ui/Button";
  import { events } from "$shared/ipc/native-events";
  import { handleNativeSection } from "$features/settings";
  import { AiAccessSign } from "$features/ai-access";
  import { loadApprovalNotice, loadApprovalWaiting } from "$features/mcp-approval";
  import { McpApprovals, McpServerSession } from "$domain/mcp-server";
  import * as m from "$shared/i18n/messages";
  import {
    chromeModalSettled,
    closeFloatCard,
    openFloatCard,
    surface as browserPage,
  } from "$domain/surface";
  import { loadToolSlot } from "$features/tools";
  // Fork (T-948): the Glance toolbar.
  import { loadGlanceBar } from "$features/glance";
  import { layout } from "$domain/layout";
  import * as toolHost from "$session/tools.svelte";
  import * as notices from "$session/notice.svelte";
  import { loadSettingsNavigation } from "$features/settings";
  import { loadLibraryPage } from "$features/library";
  import { loadHistoryPage } from "$features/history";
  import { loadSourcePage } from "$features/source";
  import { loadReaderView, readerState, toggleReader } from "$features/reader";
  import { requestReadAloud, requestStopReading } from "$session/reader.svelte";
  import { loadTranslateBar, translateActiveTab, translateState } from "$features/translate";
  import { bookmarkReveal } from "$features/bookmarks";
  import { loadTasksPage } from "$features/tasks";
  import { loadAssistPage } from "$features/assist";
  import { loadCalendarPage } from "$features/calendar";
  import { loadMailPage } from "$features/mail";
  import { loadFocusCover, loadTimePage } from "$features/time";
  import { loadResourcesPage } from "$features/resources";
  import { focus } from "$domain/time";
  import { loadNewTabSearch } from "$features/search";
  import { loadNewTab } from "$features/newtab";
  import {
    CallReturn,
    loadChromeMenu,
    ModeTabs,
    PrivateBar,
    PrivateReturn,
    Sidebar,
    SidebarSearch,
    SidebarNotice,
    UtilityTray,
  } from "$features/sidebar";
  import { IS_WINDOWS } from "$shared/platform";
  import { CAPTION_HEIGHT } from "$shared/lib/caption";
  import { installChromeMenu } from "$shared/lib/chrome-menu";
  import { installMenuFloat } from "./menu-float";
  import { essentials, tabs } from "$domain/tabs";
  /** The new tab field's menu, kept out of the graph the launcher shares. */
  const loadMenu = () => import("$shared/ui/Menu");
  /** New Note, from the menu or its shortcut: a note starts where notes are open. */
  async function newNote() {
    const profile = tabs.profile()?.id;
    if (!profile) return;
    const page = browserPage.currentPage() === "notes";
    if (!page) toolHost.open("notes");
    const { noteSession } = await import("$domain/notes");
    await noteSession(profile, page ? "page" : "sidebar")?.create();
  }
  // Settings opened from a page lands on the section that page asked for.
  function openSettings() {
    handleNativeSection("settings.section.general");
    void browserPage.open("settings");
  }
  function openSearchSettings() {
    handleNativeSection("settings.section.search");
    void browserPage.open("settings");
  }
  function openAbout() {
    handleNativeSection("settings.section.about");
    void browserPage.open("settings");
  }
  function openAccountsSettings() {
    handleNativeSection("settings.section.accounts");
    void browserPage.open("settings");
  }
  // Mail's "Sign in again" on a password account opens its editor (T-779).
  function openMailSettings() {
    handleNativeSection("settings.section.mail");
    void browserPage.open("settings");
  }
  function openAiAccessSettings() {
    handleNativeSection("settings.section.mcp-server");
    void browserPage.open("settings");
  }
  // Outside AI apps connected now; one session for the window (T-1100).
  const aiAccess = new McpServerSession();
  onMount(() => {
    void aiAccess.start().catch(() => {});
    return () => aiAccess.stop();
  });
  // The sidebar's own menu stands where the engine would offer Reload.
  // The heavy pages load on first use, so the first click on one waits for its
  // chunk. Fetch them once the window is idle: the click then finds them ready.
  // (Removed in c11c260a7 for a 4px shift of the Site panel; the cause was a
  // cascade-order tie in UtilityTray, fixed there, T-226.)
  onMount(() => {
    const warm = () => {
      for (const load of [loadSettings, loadSettingsNavigation, loadMailPage, loadCalendarPage])
        void load().catch(() => {});
    };
    const idle = window.requestIdleCallback;
    if (typeof idle === "function") {
      const id = idle.call(window, warm, { timeout: 4000 });
      return () => window.cancelIdleCallback(id);
    }
    const id = window.setTimeout(warm, 1500);
    return () => window.clearTimeout(id);
  });
  onMount(installMenuFloat);
  onMount(() =>
    installChromeMenu((event) => {
      if (!(event.target instanceof Element) || !event.target.closest(".browser-sidebar")) return;
      const active = tabs.activeTab();
      const page =
        browserPage.currentPage() === null &&
        (active?.content ?? "web") === "web" &&
        (active?.url ?? null) !== null;
      tabs.openChromeMenu(event.clientX, event.clientY, page);
    }),
  );
  onMount(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void events.uiCommand
      .listen((event) => {
        if (event.payload === "note.new") void newNote();
        else handleNativeSection(event.payload);
      })
      .then((unsubscribe) => {
        if (disposed) unsubscribe();
        else stop = unsubscribe;
      });
    // A note chosen in the launcher opens where notes already are: the page
    // if it is showing, the sidebar otherwise.
    const noteListener = events.noteOpenRequested.listen(({ payload: { profile, id } }) => {
      if (profile !== tabs.profile()?.id) return;
      const page = browserPage.currentPage() === "notes";
      if (!page) toolHost.open("notes");
      void import("$domain/notes").then(async ({ noteSession }) => {
        if (disposed || tabs.profile()?.id !== profile) return;
        await noteSession(profile, page ? "page" : "sidebar")?.requestOpen(id);
      });
    });
    return () => {
      disposed = true;
      stop?.();
      void noteListener.then((stop) => stop());
    };
  });
  let splitting = $state(false);
  let splitCancel = $state<HTMLButtonElement>();
  let releaseSplit: (() => void) | null = null;
  let splitOrigin: HTMLElement | null = null;
  let splitScope = "";
  let splitGeneration = 0;
  let pendingSplit = $state<{ scope: string; page: string } | null>(null);
  const splitTarget = () =>
    JSON.stringify([tabs.profile()?.id, tabs.activeSpaceId(), tabs.activeId()]);
  const splitContext = () =>
    JSON.stringify([splitTarget(), browserPage.currentPage(), toolHost.activeTool()]);

  function chooseSplit() {
    if (splitting || !tabs.activeId()) return;
    const page = browserPage.currentPage();
    if (page !== null) {
      if (!pendingSplit) {
        pendingSplit = { scope: splitTarget(), page };
        void browserPage.open(null);
      }
      return;
    }
    pendingSplit = null;
    const active = document.activeElement;
    splitOrigin =
      active instanceof HTMLElement && active.matches("button, input, textarea, select, a[href]")
        ? active
        : null;
    splitScope = splitContext();
    releaseSplit = expandBriefly({ fullColumn: true });
    splitting = true;
    const generation = ++splitGeneration;
    void tick().then(() => {
      if (splitting && generation === splitGeneration && document.hasFocus())
        splitCancel?.focus({ preventScroll: true });
    });
  }

  function finishSplit(restoreFocus = true) {
    splitting = false;
    releaseSplit?.();
    releaseSplit = null;
    const origin = splitOrigin;
    splitOrigin = null;
    const generation = ++splitGeneration;
    if (restoreFocus)
      void tick().then(() => {
        if (
          generation === splitGeneration &&
          document.hasFocus() &&
          origin?.isConnected &&
          !origin.closest("[hidden], [inert]") &&
          !origin.matches(":disabled") &&
          origin.getClientRects().length > 0
        )
          origin.focus({ preventScroll: true });
      });
  }

  function escapeSplit(event: KeyboardEvent) {
    if (
      (!splitting && pendingSplit === null) ||
      event.key !== "Escape" ||
      event.defaultPrevented ||
      event.isComposing ||
      event.keyCode === 229
    )
      return;
    event.preventDefault();
    event.stopPropagation();
    pendingSplit = null;
    if (splitting) finishSplit();
  }

  $effect(() => {
    const scope = splitContext();
    if (splitting && scope !== splitScope) untrack(() => finishSplit(false));
  });
  $effect(() => {
    const pending = pendingSplit;
    const page = browserPage.currentPage();
    const target = splitTarget();
    const failed = browserPage.navigationFailed();
    if (!pending) return;
    if (pending.scope !== target || failed || (page !== null && page !== pending.page))
      pendingSplit = null;
    else if (page === null) untrack(chooseSplit);
  });
  onDestroy(() => {
    splitGeneration++;
    releaseSplit?.();
  });
  let inWork = $derived(browserPage.currentPage() === "work");
  // Work, Mail and Calendar each give the window to their own page: the column
  // is the compact rail there, with no address field, and tabs open over it.
  let inMode = $derived(browserPage.isModePage(browserPage.currentPage()));
  let mode = $derived(browserPage.modeOf(browserPage.currentPage()));
  // Settings stands beside the rail the way a tool panel does. In a full-window
  // mode (Work, Mail, Calendar), the tool panel is hidden (same condition as
  // Sidebar.svelte) so the rail does not duplicate the compact header's switch.
  let paneled = $derived(
    (!inMode && toolHost.activeTool() !== null) || browserPage.currentPage() === "settings",
  );
  // A tool in full keeps the same rail beside its page, under the window's
  // own head, as Work does.
  let toolPage = $derived(browserPage.toolPage());
  let besideRail = $derived(paneled || toolPage);
  let incognito = $derived(tabs.profile()?.kind === "incognito");
  // The column's body settles in only when the environment changes, never on launch.
  let modeSwitched = $state(false);
  let shownMode: string | null = null;
  $effect(() => {
    const next = mode;
    untrack(() => {
      if (shownMode !== null && shownMode !== next) modeSwitched = true;
      shownMode = next;
    });
  });

  // Kept sites fill the row beside the tool shelf first; the rest stack in
  // rows of even columns above it. The floor is the narrowest a tile may get
  // before a row gives one up; the lead is the shelf, its rule and their gaps
  // (--dock-tile, --dock-shelf-gap), which the row beside it does not have.
  const TILE_FLOOR = 48;
  const TILE_GAP = 6;
  const SHELF_LEAD = 65;
  let sitesWidth = $state(0);
  // Until the row has been measured, the column's own width stands in for
  // it, so the first frame is already split the way the measured one will be.
  let besideRoom = $derived(sitesWidth || Math.max(0, sidebarWidth() - SHELF_LEAD));
  let beside = $derived(Math.max(1, Math.floor((besideRoom + TILE_GAP) / (TILE_FLOOR + TILE_GAP))));
  let dockColumns = $derived(
    Math.max(1, Math.floor((besideRoom + SHELF_LEAD + TILE_GAP) / (TILE_FLOOR + TILE_GAP))),
  );

  // The current tab's plate travels to the next current tab. Measured before
  // the change lands and played after it, across every list in the column.
  // Another space's list is a different sheet, so a plate never crosses to it:
  // the new space simply shows its own current tab.
  let shownActive: string | null = null;
  let shownSpace: string | null = null;
  let glideFrom: ReturnType<typeof selectionGlide.capture> = null;
  $effect.pre(() => {
    const next = tabs.activeId();
    const space = tabs.activeSpaceId();
    untrack(() => {
      if (next === shownActive) return;
      const origin = selectionGlide.capture(shownActive);
      glideFrom = space === shownSpace ? origin : null;
    });
  });
  $effect(() => {
    const next = tabs.activeId();
    const space = tabs.activeSpaceId();
    untrack(() => {
      if (next === shownActive) {
        shownSpace = space;
        return;
      }
      selectionGlide.play(glideFrom, next);
      glideFrom = null;
      shownActive = next;
      shownSpace = space;
    });
  });
  let tree = $derived(sidebarTree(tabs.sidebarNodes(), tabs.tabs()));
  let keptBeside = $derived(tree.favorites.slice(0, beside));
  let keptAbove = $derived(tree.favorites.slice(beside));
  // The rail shows one flat list. Folders and split grouping are shapes that
  // need labels, so they stay in the expanded body.
  let railTabs = $derived(
    tabs.tabs().filter((tab) => !railEssentials.some((essential) => essential.id === tab.id)),
  );
  let railEssentials = $derived(
    tree.favorites.flatMap((entry) => (entry.kind === "tab" ? [entry.tab] : [])),
  );
  // Beside a tool the rail keeps only the current tab; the switcher holds the rest.
  let railCurrent = $derived(railTabs.filter((tab) => tab.id === tabs.activeId()));
  const openSwitcher = () => void commands.tabSwitcherOpen().catch(() => false);
  let railClosable = $derived(
    new Set(tree.today.flatMap((entry) => (entry.kind === "tab" ? [entry.tab.id] : []))),
  );

  function linkCopied(copied: boolean) {
    if (copied) notices.show(m.notice_link_copied());
  }

  // Loaded when a command first asks to clear a site's data, then kept: the
  // dialog closes itself, and a native modal must never be removed while open.
  let ClearSiteData = $state.raw<Component | null>(null);
  let clearProfile = $derived(tabs.profile()?.id);
  $effect(() => {
    const target = clearRequest.pending();
    if (!target) return;
    if (target.profile !== clearProfile) {
      clearRequest.dismiss();
      return;
    }
    if (untrack(() => ClearSiteData)) return;

    let live = true;
    void loadClearSiteData().then(
      (module) => {
        if (live) ClearSiteData = module.default;
      },
      () => {
        if (!live || clearRequest.pending() !== target || clearProfile !== target.profile) return;
        clearRequest.dismiss();
        notices.show(m.surface_render_failed(), "data");
      },
    );
    return () => {
      live = false;
    };
  });

  // A floating card belongs to the page it was opened over: a tab switch, a
  // navigation or a change of surface page (Work, Mail, Calendar, settings...)
  // closes it. Each change is seen once; closing with no card open does nothing.
  let shownPage: string | null = null;
  $effect(() => {
    const key = JSON.stringify([
      tabs.activeId(),
      tabs.activeTab()?.url ?? null,
      browserPage.currentPage(),
    ]);
    untrack(() => {
      if (key === shownPage) return;
      shownPage = key;
      void closeFloatCard();
    });
  });

  // Open Location (⌘L, Alt+D) in a full-window mode has no address field to
  // reach: it hands the window back to Browse first, then asks again so the
  // field there takes the focus (or the launcher opens when no tab is in front).
  async function returnForAddress() {
    const profile = tabs.profile()?.id;
    await browserPage.close();
    if (tabs.profile()?.id !== profile || browserPage.currentPage() !== null) return;
    await commands.runCommand("url.focus");
  }

  // Requests of outside AI apps that wait for the person (T-1078). The card
  // floats in its own window; each request brings it up once. After that the
  // notice over the tab list, or the small sign where there is no such list,
  // opens it again. Declared after
  // the closing effect above: a change of page closes first, then this opens.
  const approvals = new McpApprovals();
  let offered: string[] = [];
  let approvalNoticeShown = $state(false);
  onMount(() => {
    void approvals.start().catch(() => {});
    return () => approvals.stop();
  });
  function reviewApproval() {
    void openFloatCard({ kind: "approval" }, { type: "page" });
  }
  // Rust refuses the card while another app is in front and announces the list
  // again once this window is back, so an id counts as offered only when its
  // card was taken. A page in front has the keyboard, not this document, so the
  // document's own focus says nothing here.
  let offering = false;
  async function offerApprovals() {
    if (offering) return;
    offering = true;
    try {
      for (;;) {
        const waiting = approvals.list.map((approval) => approval.id);
        if (!waiting.some((id) => !offered.includes(id))) return;
        if (!(await openFloatCard({ kind: "approval" }, { type: "page" }))) return;
        offered = waiting;
      }
    } finally {
      offering = false;
    }
  }
  $effect(() => {
    void approvals.list;
    void untrack(offerApprovals);
  });

  let handledCommand = 0;
  const screenshot = createScreenshotStore();

  // The webview host drops any command message above 64 KiB without an answer, so a whole
  // screenshot cannot go in one call (T-1132). It goes as small pieces through the same
  // command, `zsc1:<id>:<index>:<total>:<base64>`. Every piece but the last answers
  // `cancelled` (nothing saved yet); the last answers the real outcome.
  const SAVE_PIECE_CHARS = 32 * 1024;
  async function saveScreenshotInPieces(pngDataUrl: string): Promise<ScreenshotSaveOutcomeView> {
    const base64 = pngDataUrl.slice(pngDataUrl.indexOf(",") + 1);
    const total = Math.max(1, Math.ceil(base64.length / SAVE_PIECE_CHARS));
    const id = Array.from(crypto.getRandomValues(new Uint8Array(8)), (byte) =>
      byte.toString(16).padStart(2, "0"),
    ).join("");
    for (let index = 0; index < total - 1; index += 1) {
      const piece = base64.slice(index * SAVE_PIECE_CHARS, (index + 1) * SAVE_PIECE_CHARS);
      const outcome = await commands.saveScreenshot(`zsc1:${id}:${index}:${total}:${piece}`);
      if (outcome === "failed") return outcome;
    }
    const last = base64.slice((total - 1) * SAVE_PIECE_CHARS);
    return commands.saveScreenshot(`zsc1:${id}:${total - 1}:${total}:${last}`);
  }

  $effect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void screenshotNativeEvents.screenshot
      .listen((event) => {
        if (!active) return;
        if (screenshot.onCaptured(event.payload) && event.payload.error) {
          notices.show(m.screenshot_capture_failed());
        }
      })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      });
    return () => {
      active = false;
      unlisten?.();
    };
  });

  // Fork (T-1423): a page the AI translated gets the same bar as the button's.
  $effect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void screenshotNativeEvents.pageTranslated
      .listen(({ payload }) => {
        if (!active) return;
        adoptTranslation(
          payload.tab,
          { target: payload.target_lang, source: payload.source_lang, partial: payload.partial },
          tabs.tabs().find((tab) => tab.id === payload.tab)?.url ?? null,
        );
      })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      });
    return () => {
      active = false;
      unlisten?.();
    };
  });

  // Fork (T-1249): a page's right-click menu, drawn here in Zephium's own look.
  let pageMenuAsked = $state.raw<PageMenuV1 | null>(null);
  $effect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void screenshotNativeEvents.pageMenu
      .listen((event) => {
        if (active) pageMenuAsked = event.payload;
      })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      });
    return () => {
      active = false;
      unlisten?.();
    };
  });

  function requestScreenshot(mode: ScreenshotModeView) {
    screenshot.beginCapture(mode, () => notices.show(m.screenshot_capture_failed()));
    const id =
      mode === "full"
        ? "page.screenshot.full"
        : mode === "region"
          ? "page.screenshot.region"
          : "page.screenshot.visible";
    // The region picker holds the page off the screen; capture once it is back.
    void chromeModalSettled().then(() => commands.runCommand(id));
  }
  screenshot.onModeRequest(requestScreenshot);
  $effect(() => {
    const command = ui.uiCommand();
    if (command.seq === 0 || command.seq === handledCommand) return;
    handledCommand = command.seq;
    untrack(() => {
      if (command.id === "split.choose") chooseSplit();
      if (command.id === "url.focus" && inMode) void returnForAddress().catch(() => {});
      if (command.id === "tab.copyLink") void tabs.copyMenuTargetLink().then(linkCopied);
      if (command.id === "page.copyLink") void tabs.copyActiveLink().then(linkCopied);
      if (command.id === "page.qr") qrRequest.open(tabs.activeTab()?.url);
      if (command.id === "page.reader") toggleReader(tabs.activeId());
      if (command.id === "page.readAloud") requestReadAloud(tabs.activeId());
      if (command.id === "page.stopReading") requestStopReading();
      if (command.id === "page.translate")
        void translateActiveTab(tabs.activeId(), tabs.activeTab()?.url ?? null);
      if (command.id === "page.screenshot") requestScreenshot("region");
      if (command.id === "tab.clearSiteData") clearRequest.ask(tabs.takeMenuTargetUrl());
      if (command.id === "page.clearSiteData") clearRequest.ask(tabs.activeTab()?.url);
      // The PDF reader finds in its own text (T-814).
      if (!pdfShown()) {
        if (command.id === "find.show") findInPage.show(tabs.activeId());
        if (command.id === "find.next") findInPage.step(true, tabs.activeId());
        if (command.id === "find.previous") findInPage.step(false, tabs.activeId());
      }
      if (command.id.startsWith("bookmark.added=")) {
        bookmarkReveal.request(command.id.slice("bookmark.added=".length));
        toolHost.open("bookmarks");
      }
      if (command.id === "extensions.manage") void browserPage.open("extensions");
      chooseFromButtonMenu(command.id, () => void browserPage.open("extensions"));
      if (command.id === "protection.site") void toggleSiteProtection();
      if (command.id === "protection.hide") void hideElements();
      if (command.id.startsWith("focus.shut="))
        notices.show(
          m.focus_shut_notice({ site: command.id.slice("focus.shut=".length) }),
          "focus",
        );
      if (command.id === "focus.alert=finished") notices.show(m.focus_done_title(), "focus");
      if (command.id === "focus.alert=break") notices.show(m.focus_break_title(), "focus");
      if (command.id === "focus.alert=focus") notices.show(m.focus_back_title(), "focus");
    });
  });
  // A load started from the new tab keeps it on screen until the page
  // commits, so the content pane never empties between the two.
  let newTabLoad = $state<string | null>(null);
  let newTabShown = $derived.by(() => {
    const tab = tabs.activeTab();
    if (!tab || tab.url || (tab.content ?? "web") !== "web") return false;
    // A first load that failed stands in the pane instead, and the sky's
    // glass over the window would wash it out.
    if (failedPane(tab)) return false;
    return browserPage.currentPage() === null && (!tab.loading || newTabLoad === tab.id);
  });
  // Beside a new tab the window, whatever it is made of, takes on the
  // sky's light; it gives it back as a page arrives.
  let skyShown = $derived(newTabShown && newTabImage() === null);

  $effect(() => {
    const tab = tabs.activeTab();
    const idle = !!tab && !tab.url && !tab.loading && (tab.content ?? "web") === "web";
    untrack(() => {
      if (idle) newTabLoad = tab.id;
      else if (!tab || tab.url || tab.id !== newTabLoad) newTabLoad = null;
    });
  });
  // A tab with nothing to show (a first load that failed, a restored page
  // that did not load, a crash it could not recover from, a page the engine
  // replaced with an empty error document) says why in its pane.
  function failedPane(tab: TabView): boolean {
    if (!tab.failure) return false;
    if (tab.failure.covers_page) return true;
    return !tab.loading && (!tab.url || tab.availability?.state === "sleeping");
  }
  // Fork (T-812): a web page that answered with a PDF shows in Zephium's
  // reader; native has taken the page's view off the stage.
  function pdfCovered(tab: TabView | null | undefined): boolean {
    return tab?.pdf != null && browserPage.currentPage() === null;
  }
  const pdfShown = () => pdfCovered(tabs.activeTab()) || browserPage.currentPage() === "pdf";
  // A load that failed over a page still showing leaves that page in place;
  // a notice says the new address did not open.
  let failureNoticed: string | null = null;
  $effect(() => {
    const tab = tabs.activeTab();
    const failure = tab?.failure;
    const key =
      failure && tab.url && !failedPane(tab) ? `${tab.id} ${failure.url} ${failure.reason}` : null;
    untrack(() => {
      if (key === null || key === failureNoticed) return;
      failureNoticed = key;
      let host = failure?.url ?? "";
      try {
        host = new URL(host).host || host;
      } catch {
        // The address is shown as given.
      }
      notices.show(m.navigation_error_notice({ host }));
    });
  });
  // A search belongs to the page it runs in; moving to another page ends it.
  $effect(() => {
    const active = tabs.activeId();
    untrack(() => {
      if (findInPage.isOpen() && findInPage.searching() !== active) findInPage.hide();
    });
  });
  let sidebarBody = $state<ReturnType<typeof SidebarBody>>();
  function selectEssential(id: string) {
    sidebarBody?.clearSelection();
    selectTab(id);
  }
  function selectTab(id: string) {
    if (splitting) {
      if (id === tabs.activeId()) return;
      tabs.split(id);
      finishSplit();
      return;
    }
    // In Work a tab opens over the canvas; the work stays where it is. Mail
    // and Calendar have no pane: a tab there returns to Browse and shows it.
    if (inWork) requestTab(id);
    else tabs.activate(id);
  }
</script>

<svelte:window onkeydowncapture={escapeSplit} onfocus={() => void offerApprovals()} />

<!-- The player of a tab playing behind the page in front; its code loads the
     first time there is one. -->
{#snippet player(
  compact: boolean,
)}{#if mediaPlayer.view()}{#await loadMediaPlayer() then { default: MediaPlayer }}<MediaPlayer
        {compact}
      />{/await}{/if}{/snippet}

<!-- The chrome view starts at the window's corner in every shape and draws
     the gutter itself, which stays a place to drag the window by. -->
<div
  class="shell flex h-screen w-screen p-2"
  data-tauri-drag-region
  class:pb-0={inMode}
  data-caption={IS_WINDOWS || undefined}
  style:--caption-height={IS_WINDOWS ? `${CAPTION_HEIGHT}px` : undefined}
  data-zephium-active-tab={tabs.activeId() ?? ""}
  data-zephium-surface={browserPage.currentPage() ?? "browse"}
  data-private={incognito || undefined}
>
  {#if !newTabImage()}<SkyLight shown={skyShown} />{/if}
  <Sidebar
    >{#snippet browserBody(compact)}
      {#if compact && (inMode || besideRail)}
        {#if paneled && IS_WINDOWS}
          <ModeTabs compact standalone />
          <div class="rail-search"><SidebarSearch /></div>
        {:else if paneled}<ModeTabs compact standalone />{/if}
        {#if !inMode && !(toolPage && !paneled)}<AddressField {compact} /><StoreInstallRail />{/if}
      {:else if compact}
        <!-- Fork (T-1260): the rail's address field is there but not painted;
             the way back to the full column stands in its room. -->
        <div class="rail-unfold">
          <AddressField {compact} />
          {#if IS_WINDOWS}<IconButton
              icon={SidebarLeftIcon}
              label={m.ui_compact_mode()}
              onclick={toggleMode}
            />{/if}
        </div>
        <StoreInstallRail />
      {:else if !incognito && browserPage.enabledModes().length > 1}<div class="sidebar-head">
          <ModeTabs />
        </div>{:else if incognito}<div class="private-head" data-tauri-drag-region>
          <Icon icon={IncognitoIcon} size={16} /><span>{m.private_title()}</span>
        </div>{/if}
      <!-- One column in both environments: only what it lists changes, and the
           new list settles in where the old one was. -->
      {#key mode}<div class="sidebar-mode-body" data-arriving={modeSwitched}>
          {#if compact}
            <!-- Mail, Calendar and Work keep the spaces at the head of their
                 rail, and its button can fold the tab icons away (T-821). -->
            <TabRail
              entries={besideRail && !inMode ? railCurrent : railTabs}
              closable={railClosable}
              onSelect={selectTab}
              switcher={besideRail && !inMode ? openSwitcher : undefined}
              roomy={besideRail || inMode}
              foldable={inMode}
            />
          {:else}
            <!--
            The switch sits above the address field because it governs the
            whole column, field included; the tray rides the field itself,
            because everything in it acts on the page the field names.
          -->
            <AddressField {compact}>
              {#snippet trailing(page)}
                <UtilityTray
                  label={page === null
                    ? m.utilities()
                    : page.warning
                      ? m.site_info_label_status({ status: page.warning })
                      : m.site_info_label()}
                  warning={page?.warning}
                >
                  {#snippet children(open)}
                    {#snippet siteHead(name: string | null, control?: Snippet)}
                      <SiteHead {page} label={name}>{@render control?.()}</SiteHead>
                    {/snippet}
                    <BlockerShield {open} head={page ? siteHead : undefined} />
                    <ExtensionsSection />
                    <SiteDetails {page} {open} />
                  {/snippet}
                </UtilityTray>
              {/snippet}
            </AddressField>
            <!--
            Notices that belong to the page (a permission question, the hiding
            picker, the split prompt) are drawn over the top of the tab list in a
            zero-height layer, never as a row of their own: the list stays where
            it is while they come and go (DEC-022, T-217).
          -->
            <div class="notice-layer" data-notice-layer>
              <div class="notice-layer-body">
                <!-- A mode floats its page over the whole window, sidebar included. -->
                {#if approvals.current}{@const waiting =
                    approvals.current}{#await loadApprovalNotice() then { default: ApprovalNotice }}<ApprovalNotice
                      approval={waiting}
                      onreview={reviewApproval}
                      onpresence={(shown) => (approvalNoticeShown = shown)}
                    />{/await}{/if}
                {#if !inMode}<SidebarPagePermission />{/if}
                <HidingBar />
                {#if translateState.view(tabs.activeId())}{#await loadTranslateBar() then { default: TranslateBar }}<TranslateBar
                    />{/await}{/if}
                {#if splitting}<div class="flex shrink-0 items-center gap-1 px-3 py-1">
                    <p class="flex-1 text-[12px] text-accent" aria-live="polite">
                      {m.choose_split()}
                    </p>
                    <Button variant="ghost" bind:ref={splitCancel} onclick={() => finishSplit()}
                      >{m.action_cancel()}</Button
                    >
                  </div>{/if}
              </div>
            </div>
            <SidebarBody
              bind:this={sidebarBody}
              pinned={tree.pinned}
              today={tree.today}
              {splitting}
              onSelect={selectTab}
            ></SidebarBody>
            <!-- Brief notices and downloads sit at the foot of the column, by the dock. -->
            <SidebarNotice />
            {#if tabs.profile()?.id}<DownloadStatus
                profile={tabs.profile()!.id}
                onopen={() => toolHost.open("downloads")}
              />{/if}
            <UpdateNotice view="cards" />
            <PrivateReturn />
            {@render player(false)}
          {/if}
        </div>{/key}
    {/snippet}{#snippet dock(compact)}{#if compact && incognito}{@render player(true)}<PrivateBar
          compact
        />{:else if compact}{@render player(true)}{#if tabs.profile()?.id && !inMode}<DownloadPulse
            profile={tabs.profile()?.id ?? ""}
          />{/if}<PrivateReturn compact /><UpdateNotice
          view="glyph"
          onabout={openAbout}
        />{#if inMode}<CallReturn />{/if}<Dock compact roomy={besideRail} foldable={inMode}>
          {#snippet pins()}<PinnedExtensions compact />{/snippet}
          {#snippet sites()}<EssentialsRail
              entries={railEssentials}
              onSelect={selectTab}
            />{/snippet}
        </Dock>{:else if incognito}
        <!-- A private window keeps nothing, so it has no tools or kept sites;
             its foot names the scope and closes it. -->
        <PrivateBar />{:else}<Dock>
          {#snippet pins()}<PinnedExtensions />{/snippet}
          {#snippet above()}
            <div
              class="dock-sites"
              data-essentials-drop
              data-over={tabDrag.overEssentials()}
              hidden={keptAbove.length === 0}
            >
              <TabList
                entries={keptAbove}
                section="favorites"
                variant="essentials"
                columns={dockColumns}
                label={m.essentials()}
                {splitting}
                onSelect={selectEssential}
                >{#snippet essentialTile(props)}<EssentialTile {...props} />{/snippet}</TabList
              >
            </div>
          {/snippet}
          {#snippet sites()}
            <div
              class="dock-sites"
              bind:clientWidth={sitesWidth}
              data-essentials-drop
              data-over={tabDrag.overEssentials()}
              data-empty={tree.favorites.length === 0}
            >
              {#if tree.favorites.length === 0}<span class="dock-sites-hint"
                  >{m.essential_drop_hint()}</span
                >{/if}
              <TabList
                entries={keptBeside}
                section="favorites"
                variant="essentials"
                label={m.essentials()}
                {splitting}
                onSelect={selectEssential}
                >{#snippet essentialTile(props)}<EssentialTile {...props} />{/snippet}</TabList
              >
            </div>
            {#if tabDrag.moveFailed()}<p class="sidebar-move-error" role="alert">
                {m.essential_move_failed()}
              </p>{/if}
          {/snippet}
        </Dock>{/if}{/snippet}{#snippet sign(
      compact,
    )}{#if approvals.current && !approvalNoticeShown}{@const waiting =
          approvals.current}{#await loadApprovalWaiting() then { default: ApprovalWaiting }}<ApprovalWaiting
            approval={waiting}
            count={approvals.waiting}
            {compact}
            onreview={reviewApproval}
          />{/await}{/if}<AiAccessSign
        session={aiAccess}
        {compact}
        onsettings={openAiAccessSettings}
      />{/snippet}{#snippet settingsNavigation()}{#await loadSettingsNavigation() then { default: SettingsNavigation }}<SettingsNavigation
        />{/await}{/snippet}{#snippet toolPanel(kind)}<LazyView
        loader={loadToolSlot}
        loadingLabel={m.surface_loading()}
        failureLabel={m.surface_render_failed()}
        retryLabel={m.surface_retry()}
        >{#snippet children(View)}<View
            tool={kind}
            profile={tabs.profile()?.id ?? "unbound"}
            onclose={toolHost.close}
          />{/snippet}</LazyView
      >{/snippet}</Sidebar
  >
  <div class="stage-column">
    {#if browserPage.navigationFailed()}<div class="navigation-error" role="alert">
        {m.browser_nav_failed()}
      </div>{/if}
    {#if focus.cover() !== null && browserPage.currentPage() === null}
      <!-- Focus shuts the site this tab shows; native has taken the page off
         the stage, so this stands where it was. -->
      <main class="internal-stage">
        <div class="stage-page">
          <LazyView
            loader={loadFocusCover}
            loadingLabel={m.surface_loading()}
            failureLabel={m.surface_render_failed()}
            retryLabel={m.surface_retry()}
            >{#snippet children(View)}<View site={focus.cover() ?? ""} />{/snippet}</LazyView
          >
        </div>
      </main>
    {:else if (tabs.activeTab()?.availability?.state === "waiting_for_capacity" || tabs.activeTab()?.availability?.state === "blocked_by_capacity") && browserPage.currentPage() === null}
      {@const capacityTab = tabs.activeTab()}
      <main class="internal-stage">
        {#if capacityTab}<LazyView
            loader={loadTabCapacityState}
            loadingLabel={m.surface_loading()}
            failureLabel={m.surface_render_failed()}
            retryLabel={m.surface_retry()}
            >{#snippet children(View)}<View tab={capacityTab} />{/snippet}</LazyView
          >{/if}
      </main>
    {:else if tabs.activeTab() && failedPane(tabs.activeTab()!) && browserPage.currentPage() === null}
      {@const failedTab = tabs.activeTab()}
      {@const failure = failedTab?.failure}
      <!-- A page that could not be shown: the pane says why instead of staying blank. -->
      <main class="min-w-0 flex-1 ps-2">
        <div class="content-pane h-full w-full overflow-hidden">
          {#if failedTab && failure}<LazyView
              loader={loadNavigationError}
              loadingLabel={m.surface_loading()}
              failureLabel={m.surface_render_failed()}
              retryLabel={m.surface_retry()}
              >{#snippet children(View)}<View tab={failedTab} {failure} />{/snippet}</LazyView
            >{/if}
        </div>
      </main>
    {:else if readerState.isOpenFor(tabs.activeId()) && browserPage.currentPage() === null}
      <!-- Fork (T-947): Zephium-owned reader view in the same content pane. -->
      <main class="min-w-0 flex-1 ps-2">
        <div class="content-pane h-full w-full overflow-hidden">
          <LazyView
            loader={loadReaderView}
            loadingLabel={m.surface_loading()}
            failureLabel={m.surface_render_failed()}
            retryLabel={m.surface_retry()}>{#snippet children(View)}<View />{/snippet}</LazyView
          >
        </div>
      </main>
    {:else if pdfCovered(tabs.activeTab())}
      {@const pdfTab = tabs.activeTab()}
      <!-- Fork (T-812): stands exactly where the page's view stood. -->
      <main class="min-w-0 flex-1 ps-2">
        <div class="content-pane h-full w-full overflow-hidden">
          {#if pdfTab}{#key `${pdfTab.id} ${pdfTab.pdf}`}<LazyView
                loader={loadPdfViewer}
                loadingLabel={m.surface_loading()}
                failureLabel={m.surface_render_failed()}
                retryLabel={m.surface_retry()}
                >{#snippet children(View)}<View
                    tab={pdfTab.id}
                    serial={pdfTab.pdf}
                  />{/snippet}</LazyView
              >{/key}{/if}
        </div>
      </main>
    {:else if newTabShown}
      <!--
      A tab opened straight to an address is loading before it has a URL; it
      goes to its page rather than flashing the new tab first.
      Occupies exactly the rect a content WebView would, so moving between a
      page and the new tab never changes the window's shape. The inline start
      inset matches the core layout gap between chrome and content.
    -->
      <main class="min-w-0 flex-1 ps-2" data-zephium-new-tab>
        <!-- New Tab paints its own ground, so its dock can open onto the frame. -->
        <div class="content-pane h-full w-full overflow-hidden" data-ground="own">
          <LazyView
            loader={loadNewTab}
            loadingLabel={m.surface_loading()}
            failureLabel={m.surface_render_failed()}
            retryLabel={m.surface_retry()}
            >{#snippet children(NewTab)}<NewTab
                oncustomize={openSettings}
                ontasks={() => void browserPage.open("tasks")}
                ontime={() => void browserPage.open("time")}
                >{#snippet search()}{#key tabs.activeId()}<LazyView
                      loader={loadNewTabSearch}
                      loadingLabel={m.surface_loading()}
                      failureLabel={m.surface_render_failed()}
                      retryLabel={m.surface_retry()}
                      >{#snippet children(Search)}<Search
                          tabId={tabs.activeId()}
                          {loadMenu}
                          onsettings={openSearchSettings}
                        />{/snippet}</LazyView
                    >{/key}{/snippet}</NewTab
              >{/snippet}</LazyView
          >
        </div>
      </main>
    {/if}
    {#if browserPage.currentPage() !== null}
      <main class="internal-stage">
        <!-- Each destination arrives as its own page: the ground settles in
           while its content rises onto it. -->
        {#key browserPage.currentPage()}<div
            class="stage-page"
            data-page={browserPage.currentPage()}
          >
            <RenderBoundary title={m.surface_render_failed()} retryLabel={m.surface_retry()}>
              {#if browserPage.currentPage() === "settings"}
                <LazyView
                  loader={loadSettings}
                  loadingLabel={m.surface_loading()}
                  failureLabel={m.surface_render_failed()}
                  retryLabel={m.surface_retry()}
                  >{#snippet children(View)}<View />{/snippet}</LazyView
                >
              {:else if browserPage.currentPage() === "extensions"}
                <LazyView
                  loader={loadWebExtensionManager}
                  loadingLabel={m.surface_loading()}
                  failureLabel={m.surface_render_failed()}
                  retryLabel={m.surface_retry()}
                  >{#snippet children(View)}<View />{/snippet}</LazyView
                >
              {:else if browserPage.currentPage() === "work"}
                {#key tabs.profile()?.id}<LazyView
                    loader={loadWorkWorkspace}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View />{/snippet}</LazyView
                  >{/key}
              {:else if browserPage.currentPage() === "mail"}
                {#key tabs.profile()?.id}<LazyView
                    loader={loadMailPage}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View
                        onopenaccounts={openAccountsSettings}
                        onopenmailsettings={openMailSettings}
                      />{/snippet}</LazyView
                  >{/key}
              {:else if browserPage.currentPage() === "calendar"}
                {#key tabs.profile()?.id}<LazyView
                    loader={loadCalendarPage}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View
                        onopenaccounts={openAccountsSettings}
                      />{/snippet}</LazyView
                  >{/key}
              {:else if browserPage.currentPage() === "notes"}
                {#key tabs.profile()?.id}<LazyView
                    loader={loadNotesPage}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View
                        profile={tabs.profile()?.id ?? ""}
                        onclose={() => void browserPage.close()}
                      />{/snippet}</LazyView
                  >{/key}
              {:else if browserPage.currentPage() === "tasks"}
                <LazyView
                  loader={loadTasksPage}
                  loadingLabel={m.surface_loading()}
                  failureLabel={m.surface_render_failed()}
                  retryLabel={m.surface_retry()}
                  >{#snippet children(View)}<View />{/snippet}</LazyView
                >
              {:else if browserPage.currentPage() === "time"}
                {#key tabs.profile()?.id}<LazyView
                    loader={loadTimePage}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View />{/snippet}</LazyView
                  >{/key}
              {:else if browserPage.currentPage() === "resources"}
                <LazyView
                  loader={loadResourcesPage}
                  loadingLabel={m.surface_loading()}
                  failureLabel={m.surface_render_failed()}
                  retryLabel={m.surface_retry()}
                  >{#snippet children(View)}<View />{/snippet}</LazyView
                >
              {:else if browserPage.currentPage() === "ask"}
                {#key tabs.profile()?.id}<LazyView
                    loader={loadAssistPage}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View />{/snippet}</LazyView
                  >{/key}
              {:else if browserPage.currentPage() === "history"}
                <LazyView
                  loader={loadHistoryPage}
                  loadingLabel={m.surface_loading()}
                  failureLabel={m.surface_render_failed()}
                  retryLabel={m.surface_retry()}
                  >{#snippet children(View)}<View />{/snippet}</LazyView
                >
              {:else if browserPage.currentPage() === "pdf"}
                {#key tabs.activeId()}<LazyView
                    loader={loadPdfViewer}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View
                        tab={tabs.activeId() ?? ""}
                      />{/snippet}</LazyView
                  >{/key}
              {:else if browserPage.currentPage() === "source"}
                {#key tabs.activeId()}<LazyView
                    loader={loadSourcePage}
                    loadingLabel={m.surface_loading()}
                    failureLabel={m.surface_render_failed()}
                    retryLabel={m.surface_retry()}
                    >{#snippet children(View)}<View
                        tab={tabs.activeId() ?? ""}
                      />{/snippet}</LazyView
                  >{/key}
              {:else}
                <LazyView
                  loader={loadLibraryPage}
                  loadingLabel={m.surface_loading()}
                  failureLabel={m.surface_render_failed()}
                  retryLabel={m.surface_retry()}
                  >{#snippet children(View)}<View kind="downloads" />{/snippet}</LazyView
                >{/if}
            </RenderBoundary>
          </div>{/key}
      </main>
    {/if}
    <AskSheet />
  </div>
</div>
{#if layout.glance()}{#await loadGlanceBar() then { default: GlanceBar }}<GlanceBar />{/await}{/if}
{#if ClearSiteData}<ClearSiteData />{/if}
{#if screenshot.phase() !== "idle"}
  {#await loadScreenshotOverlay() then { default: ScreenshotOverlay }}
    <ScreenshotOverlay
      store={screenshot}
      onSave={saveScreenshotInPieces}
      onNotice={(msg) => notices.show(msg)}
    />
  {/await}
{/if}
{#if pageMenuAsked}
  {#await loadPageMenu() then { default: PageMenu }}
    <PageMenu request={pageMenuAsked} />
  {/await}
{/if}
{#if tabs.tabMenuRequest()}
  {#await loadTabMenu() then { default: TabMenu }}
    <TabMenu />
  {/await}
{/if}
{#if essentials.editing() !== null}
  {#key essentials.editing()}
    {#await loadEssentialEdit() then { default: EssentialEdit }}
      <EssentialEdit />
    {/await}
  {/key}
{/if}
{#if tabs.chromeMenuRequest()}
  {#await loadChromeMenu() then { default: ChromeMenu }}
    <ChromeMenu />
  {/await}
{/if}

<style>
  .stage-column {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .stage-column > :global(main) {
    flex: 1;
    min-height: 0;
  }

  /* Names the window where the modes stand in a normal one (T-1224). */
  .private-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 8px;
    block-size: 32px;
    margin-block-end: 6px;
    border-radius: var(--radius-row);
    background: var(--color-fill);
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 600;
  }

  .rail-unfold {
    position: relative;
  }

  .rail-unfold > :global(.icon-button) {
    position: absolute;
    inset-block-start: 4px;
    inset-inline-start: 50%;
    transform: translateX(-50%);
  }

  .rail-search {
    display: flex;
    justify-content: center;
    margin-block: 8px 14px;
  }

  .rail-search :global(.icon-button) {
    width: var(--row-sidebar);
    height: var(--row-sidebar);
    border-radius: var(--radius-row);
  }

  .sidebar-mode-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  /* A zero-height anchor between the field and the list: what it holds is laid
     over the top of the list, so showing or hiding it moves nothing. */
  .notice-layer {
    position: relative;
    z-index: 40;
    flex: none;
    block-size: 0;
  }

  .notice-layer-body {
    position: absolute;
    inset-block-start: 0;
    inset-inline: 0;
    border-radius: var(--radius-row);
    background: var(--color-surface, canvas);
    box-shadow: var(--shadow-tile);
  }

  .notice-layer-body:not(:has(> *)) {
    display: none;
  }

  .sidebar-mode-body[data-arriving="true"] {
    /* Release the opacity backdrop root after entry so descendant menus can blur. */
    animation: mode-body-in var(--motion-base) var(--ease-emphasized) backwards;
  }

  @keyframes mode-body-in {
    from {
      opacity: 0;
      translate: 0 6px;
    }
  }
</style>
