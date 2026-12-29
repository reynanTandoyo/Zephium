import type {
  CalendarChanged,
  CalendarOpenRequested,
  WorkEnvironmentChanged,
  WorkChanged,
  WorkHumanChanged,
  WorkDecisionPreferenceChanged,
  WorkModelsChanged,
  PanelState,
  PageAssistChanged,
  ProfilesView,
  FaviconsView,
  NoteOpenRequested,
  NoteChanges,
  ResourceChanged,
  DownloadsChanged,
  BlockerStatusChanged,
  BrowserCredentialCapabilityChanged,
  FocusChanged,
  ExtensionActionFailed,
  ExtensionActionShortcut,
  ExtensionActionsChanged,
  FindResultView,
  FloatCardStateV1,
  PageMenuV1,
  ScreenshotCapturedView,
  ImportJobView,
  ItemsChanged,
  KeymapChanged,
  MailChanged,
  MailComposeRequested,
  MailShowInbox,
  McpServerAgentTabs,
  McpServerApprovals,
  McpServerChanged,
  MiniView,
  LayoutChanged,
  MediaPlayerChanged,
  OperationProcessed,
  OutsideOpenRequested,
  PagePermissionPromptChanged,
  RuntimeStatusChanged,
  SearchChanged,
  TabChanged,
  UiCommand,
  VoiceChanged,
  VoiceLevels,
  SwipeScroll,
  WebExtensionAccessRequested,
  WebExtensionStoreClicked,
} from "./bindings";

/** A page the AI translated: closed values, no page text and no address. */
export type PageTranslated = {
  tab: string;
  target_lang: string;
  source_lang: string | null;
  partial: boolean;
};

/** A Mail list the AI wrote: its name only. */
export type MailListsChanged = {
  list: "searches" | "rules" | "contacts";
};

/** A saved list the AI or an Undo wrote: its name only. */
export type SavedChanged = {
  list: "bookmarks" | "reading_list";
};

type PayloadEvent<T> = { payload: T };
type Listener<T> = (event: PayloadEvent<T>) => void;
type PresentationTab = { tab: TabChanged; active: string | null };
type MiniPresentation = { tab: TabChanged };

function scopedEvent<T>(name: string) {
  return {
    listen(listener: Listener<T>): Promise<() => void> {
      const handler = (event: Event) => listener({ payload: (event as CustomEvent<T>).detail });
      window.addEventListener(name, handler);
      return Promise.resolve(() => window.removeEventListener(name, handler));
    },
  };
}

// Rust delivers these directly into the intended WebView. Do not replace this
// with @tauri-apps/api/event: its listen command accepts a caller-selected
// target, which would let the launcher panel subscribe to main-window state.
export const nativeEventNames = {
  windowsReputationManaged: "zephium:windows-reputation-managed",
  calendarChanged: "zephium:calendar-changed",
  calendarOpenRequested: "zephium:calendar-open-requested",
  workEnvironmentChanged: "zephium:work-environment-changed",
  workChanged: "zephium:work-changed",
  workHumanChanged: "zephium:work-human-changed",
  workDecisionPreferenceChanged: "zephium:work-decision-preference-changed",
  workModelsChanged: "zephium:work-models-changed",
  pageAssistChanged: "zephium:page-assist-changed",
  panelState: "zephium:panel-state",
  mini: "zephium:mini",
  miniPresentation: "zephium:mini-presentation",
  favicons: "zephium:favicons",
  noteOpenRequested: "zephium:note-open-requested",
  resourceChanged: "zephium:resource-changed",
  notesChanged: "zephium:notes-changed",
  downloadsChanged: "zephium:downloads-changed",
  resourceClose: "zephium:resource-close",
  resourceCloseCancelled: "zephium:resource-close-cancelled",
  browserCredentialCapabilityChanged: "zephium:browser-credential-capability",
  itemsChanged: "zephium:items",
  tabChanged: "zephium:tab",
  extensionActionsChanged: "zephium:extension-actions",
  extensionActionFailed: "zephium:extension-action-failed",
  extensionActionShortcut: "zephium:extension-action-shortcut",
  pagePermissionPromptChanged: "zephium:page-permission-prompt",
  webExtensionAccessRequested: "zephium:web-extension-access",
  webExtensionStoreClicked: "zephium:web-extension-store-click",
  webExtensionDropped: "zephium:web-extension-dropped",
  browserReturn: "zephium:browser-return",
  presentationTab: "zephium:presentation-tab",
  uiCommand: "zephium:ui-command",
  keymapChanged: "zephium:keymap-changed",
  mailChanged: "zephium:mail-changed",
  mailCompose: "zephium:mail-compose",
  mailShowInbox: "zephium:mail-show-inbox",
  mailListsChanged: "zephium:mail-lists-changed",
  savedChanged: "zephium:saved-changed",
  mcpServerChanged: "zephium:mcp-server-changed",
  mcpServerApprovals: "zephium:mcp-server-approvals",
  mcpServerAgentTabs: "zephium:mcp-server-agent-tabs",
  importProgress: "zephium:import-progress",
  find: "zephium:find",
  screenshot: "zephium:screenshot",
  pageTranslated: "zephium:page-translated",
  pageMenu: "zephium:page-menu",
  floatCard: "zephium:float-card",
  searchChanged: "zephium:search",
  layoutChanged: "zephium:layout",
  mediaPlayerChanged: "zephium:media-player",
  operationProcessed: "zephium:operation-processed",
  outsideOpenRequested: "zephium:outside-open",
  runtimeStatusChanged: "zephium:runtime-status",
  blockerStatusChanged: "zephium:blocker-status",
  focusChanged: "zephium:focus",
  voiceChanged: "zephium:voice-changed",
  voiceLevels: "zephium:voice-levels",
  swipeScroll: "zephium:swipe",
  profilesChanged: "zephium:profiles",
} as const;

export const events = {
  windowsReputationManaged: scopedEvent<boolean>(nativeEventNames.windowsReputationManaged),
  calendarChanged: scopedEvent<CalendarChanged>(nativeEventNames.calendarChanged),
  calendarOpenRequested: scopedEvent<CalendarOpenRequested>(nativeEventNames.calendarOpenRequested),
  workEnvironmentChanged: scopedEvent<WorkEnvironmentChanged>(
    nativeEventNames.workEnvironmentChanged,
  ),
  workChanged: scopedEvent<WorkChanged>(nativeEventNames.workChanged),
  workHumanChanged: scopedEvent<WorkHumanChanged>(nativeEventNames.workHumanChanged),
  workDecisionPreferenceChanged: scopedEvent<WorkDecisionPreferenceChanged>(
    nativeEventNames.workDecisionPreferenceChanged,
  ),
  workModelsChanged: scopedEvent<WorkModelsChanged>(nativeEventNames.workModelsChanged),
  pageAssistChanged: scopedEvent<PageAssistChanged>(nativeEventNames.pageAssistChanged),
  favicons: scopedEvent<FaviconsView>(nativeEventNames.favicons),
  noteOpenRequested: scopedEvent<NoteOpenRequested>(nativeEventNames.noteOpenRequested),
  resourceClose: scopedEvent<string>(nativeEventNames.resourceClose),
  resourceCloseCancelled: scopedEvent<string>(nativeEventNames.resourceCloseCancelled),
  resourceChanged: scopedEvent<ResourceChanged>(nativeEventNames.resourceChanged),
  notesChanged: scopedEvent<NoteChanges>(nativeEventNames.notesChanged),
  downloadsChanged: scopedEvent<DownloadsChanged>(nativeEventNames.downloadsChanged),
  panelState: scopedEvent<PanelState>(nativeEventNames.panelState),
  mini: scopedEvent<MiniView>(nativeEventNames.mini),
  miniPresentation: scopedEvent<MiniPresentation>(nativeEventNames.miniPresentation),
  browserCredentialCapabilityChanged: scopedEvent<BrowserCredentialCapabilityChanged>(
    nativeEventNames.browserCredentialCapabilityChanged,
  ),
  itemsChanged: scopedEvent<ItemsChanged>(nativeEventNames.itemsChanged),
  tabChanged: scopedEvent<TabChanged>(nativeEventNames.tabChanged),
  extensionActionsChanged: scopedEvent<ExtensionActionsChanged>(
    nativeEventNames.extensionActionsChanged,
  ),
  extensionActionFailed: scopedEvent<ExtensionActionFailed>(nativeEventNames.extensionActionFailed),
  extensionActionShortcut: scopedEvent<ExtensionActionShortcut>(
    nativeEventNames.extensionActionShortcut,
  ),
  pagePermissionPromptChanged: scopedEvent<PagePermissionPromptChanged>(
    nativeEventNames.pagePermissionPromptChanged,
  ),
  webExtensionAccessRequested: scopedEvent<WebExtensionAccessRequested>(
    nativeEventNames.webExtensionAccessRequested,
  ),
  webExtensionStoreClicked: scopedEvent<WebExtensionStoreClicked>(
    nativeEventNames.webExtensionStoreClicked,
  ),
  /** The path of an extension package dropped on the browser. */
  webExtensionDropped: scopedEvent<string>(nativeEventNames.webExtensionDropped),
  browserReturn: scopedEvent<ItemsChanged>(nativeEventNames.browserReturn),
  presentationTab: scopedEvent<PresentationTab>(nativeEventNames.presentationTab),
  uiCommand: scopedEvent<UiCommand>(nativeEventNames.uiCommand),
  keymapChanged: scopedEvent<KeymapChanged>(nativeEventNames.keymapChanged),
  mailChanged: scopedEvent<MailChanged>(nativeEventNames.mailChanged),
  mailCompose: scopedEvent<MailComposeRequested>(nativeEventNames.mailCompose),
  mailShowInbox: scopedEvent<MailShowInbox>(nativeEventNames.mailShowInbox),
  mailListsChanged: scopedEvent<MailListsChanged>(nativeEventNames.mailListsChanged),
  savedChanged: scopedEvent<SavedChanged>(nativeEventNames.savedChanged),
  mcpServerChanged: scopedEvent<McpServerChanged>(nativeEventNames.mcpServerChanged),
  mcpServerApprovals: scopedEvent<McpServerApprovals>(nativeEventNames.mcpServerApprovals),
  mcpServerAgentTabs: scopedEvent<McpServerAgentTabs>(nativeEventNames.mcpServerAgentTabs),
  importProgress: scopedEvent<ImportJobView>(nativeEventNames.importProgress),
  find: scopedEvent<FindResultView>(nativeEventNames.find),
  screenshot: scopedEvent<ScreenshotCapturedView>(nativeEventNames.screenshot),
  pageTranslated: scopedEvent<PageTranslated>(nativeEventNames.pageTranslated),
  pageMenu: scopedEvent<PageMenuV1>(nativeEventNames.pageMenu),
  /** The card the float window shows now, or none, with its generation. */
  floatCard: scopedEvent<FloatCardStateV1>(nativeEventNames.floatCard),
  searchChanged: scopedEvent<SearchChanged>(nativeEventNames.searchChanged),
  layoutChanged: scopedEvent<LayoutChanged>(nativeEventNames.layoutChanged),
  mediaPlayerChanged: scopedEvent<MediaPlayerChanged>(nativeEventNames.mediaPlayerChanged),
  operationProcessed: scopedEvent<OperationProcessed>(nativeEventNames.operationProcessed),
  outsideOpenRequested: scopedEvent<OutsideOpenRequested>(nativeEventNames.outsideOpenRequested),
  runtimeStatusChanged: scopedEvent<RuntimeStatusChanged>(nativeEventNames.runtimeStatusChanged),
  blockerStatusChanged: scopedEvent<BlockerStatusChanged>(nativeEventNames.blockerStatusChanged),
  focusChanged: scopedEvent<FocusChanged>(nativeEventNames.focusChanged),
  voiceChanged: scopedEvent<VoiceChanged>(nativeEventNames.voiceChanged),
  voiceLevels: scopedEvent<VoiceLevels>(nativeEventNames.voiceLevels),
  swipeScroll: scopedEvent<SwipeScroll>(nativeEventNames.swipeScroll),
  profilesChanged: scopedEvent<ProfilesView>(nativeEventNames.profilesChanged),
};
