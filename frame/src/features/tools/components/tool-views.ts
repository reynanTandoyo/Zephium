import type { ToolKind } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import {
  Note01Icon,
  CheckListIcon,
  HourglassIcon,
  HistoryIcon,
  Download01Icon,
  Bookmark02Icon,
  BookOpen01Icon,
  BubbleChatIcon,
  ComputerActivityIcon,
} from "@hugeicons/core-free-icons";
export const tools = {
  notes: {
    title: m.tool_notes,
    description: m.tool_notes_help,
    empty: m.tool_notes_empty,
    icon: Note01Icon,
    load: () => import("./previews/NotesView.svelte"),
  },
  tasks: {
    title: m.tool_tasks,
    description: m.tool_tasks_help,
    empty: m.tool_tasks_empty,
    icon: CheckListIcon,
    load: () => import("./previews/TasksView.svelte"),
  },
  ai: {
    title: m.panel_ask_zephium,
    description: m.tool_zephium_help,
    empty: m.panel_ask_zephium,
    icon: BubbleChatIcon,
    load: () => import("./previews/ChatView.svelte"),
  },
  history: {
    title: m.browser_history_title,
    description: m.history_empty_help,
    empty: m.browser_history_empty,
    icon: HistoryIcon,
    load: () => import("./previews/HistoryView.svelte"),
  },
  downloads: {
    title: m.browser_downloads_title,
    description: m.browser_downloads_description,
    empty: m.browser_downloads_empty,
    icon: Download01Icon,
    load: () => import("./previews/DownloadsView.svelte"),
  },
  bookmarks: {
    title: m.tool_bookmarks,
    description: m.tool_bookmarks_help,
    empty: m.bookmarks_empty,
    icon: Bookmark02Icon,
    load: () => import("./previews/BookmarksView.svelte"),
  },
  time: {
    title: m.tool_time,
    description: m.tool_time_help,
    empty: m.tool_time_empty,
    icon: HourglassIcon,
    load: () => import("./previews/TimeView.svelte"),
  },
  // Fork (T-837): Zephium's own CPU, memory and GPU use.
  resources: {
    title: m.tool_resources,
    description: m.tool_resources_help,
    empty: m.tool_resources_empty,
    icon: ComputerActivityIcon,
    load: () => import("./previews/ResourcesView.svelte"),
  },
  // Fork (T-953): Reading list (save for later).
  reading_list: {
    title: m.reading_list_title,
    description: m.reading_list_empty_help,
    empty: m.reading_list_empty,
    icon: BookOpen01Icon,
    load: () => import("./previews/ReadingListView.svelte"),
  },
} satisfies Record<ToolKind, unknown>;
