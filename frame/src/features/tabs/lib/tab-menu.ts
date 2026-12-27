import {
  ArrowDown01Icon,
  ArrowReloadHorizontalIcon,
  BookmarkAdd01Icon,
  BookOpen01Icon,
  Cancel01Icon,
  CancelCircleIcon,
  Clock01Icon,
  Copy01Icon,
  Delete02Icon,
  Folder01Icon,
  FolderAddIcon,
  FolderMinusIcon,
  LayoutTwoColumnIcon,
  Link01Icon,
  Moon02Icon,
  MoveToIcon,
  PencilEdit02Icon,
  PinIcon,
  PinOffIcon,
  StopIcon,
  VideoOffIcon,
  VolumeHighIcon,
  VolumeMute01Icon,
} from "@hugeicons/core-free-icons";
import * as m from "$shared/i18n/messages";
import type { SpaceView, TabMenuContext } from "$shared/ipc/bindings";
import type { MenuAction, MenuEntry } from "$shared/ui/Menu";

function stopCaptureLabel(ctx: TabMenuContext): string {
  const { capture_camera: camera, capture_microphone: mic, media_only: mediaOnly } = ctx;
  if (mediaOnly) {
    if (camera && mic) return m.native_capture_stop_camera_and_microphone();
    if (camera) return m.native_capture_stop_camera();
    return m.native_capture_stop_microphone();
  }
  if (camera && mic) return m.native_stop_camera_and_microphone();
  if (camera) return m.native_stop_camera();
  return m.native_stop_microphone();
}

export function tabMenuActions(ctx: TabMenuContext): MenuAction[] {
  if (ctx.media_only) return [];
  return [
    { id: "reload", label: m.native_refresh(), icon: ArrowReloadHorizontalIcon },
    {
      id: "duplicate",
      label: m.native_duplicate_tab(),
      icon: Copy01Icon,
      disabled: !ctx.page,
    },
    {
      id: "copyLink",
      label: m.native_copy_link(),
      icon: Link01Icon,
      disabled: !ctx.page,
    },
    {
      id: "bookmark",
      label: m.native_bookmark_tab(),
      icon: BookmarkAdd01Icon,
      disabled: !ctx.page,
    },
    {
      id: "readingList",
      label: m.reading_list_add_page(),
      icon: BookOpen01Icon,
      disabled: !ctx.page,
    },
    { id: "close", label: m.native_close_tab(), icon: Cancel01Icon },
  ];
}

/**
 * Fork (T-949): what the menu knows of tab groups. `groupable` is true for an
 * open tab (not an Essential or a pinned one); `groups` are the space's groups
 * and `current` the one this tab is in.
 */
export type TabMenuGroups = {
  groupable: boolean;
  groups: readonly { id: string; name: string }[];
  current: string | null;
};

export const AGENT_STOP = "agentStop";
/** Fork (T-1305): opens the Edit window for an Essential, not a native command. */
export const ESSENTIAL_EDIT = "essentialEdit";
export const GROUP_NEW = "group=new";
export const GROUP_OUT = "group=out";
const GROUP_PREFIX = "group=";

/** The group a menu id names: `null` for "no group", `undefined` for any other id. */
export function parseGroupId(id: string): string | null | undefined {
  if (id === GROUP_OUT) return null;
  if (!id.startsWith(GROUP_PREFIX) || id === GROUP_NEW) return undefined;
  const group = id.slice(GROUP_PREFIX.length);
  return group === "" ? undefined : group;
}

function groupEntries(info: TabMenuGroups): MenuEntry[] {
  if (!info.groupable) return [];
  const others = info.groups.filter((group) => group.id !== info.current);
  const entries: MenuEntry[] = [
    { kind: "item", id: GROUP_NEW, label: m.tab_group_add_to_new(), icon: FolderAddIcon },
  ];
  if (others.length > 0) {
    entries.push({
      kind: "submenu",
      label: m.tab_group_move_to(),
      icon: MoveToIcon,
      entries: others.map((group) => ({
        kind: "item" as const,
        id: `${GROUP_PREFIX}${group.id}`,
        label: group.name,
        icon: Folder01Icon,
      })),
    });
  }
  if (info.current !== null) {
    entries.push({
      kind: "item",
      id: GROUP_OUT,
      label: m.tab_group_remove(),
      icon: FolderMinusIcon,
    });
  }
  return entries;
}

export function tabMenuEntries(
  ctx: TabMenuContext,
  spaces: readonly SpaceView[],
  activeSpaceId: string | null,
  isPrivate: boolean,
  tabGroups: TabMenuGroups = { groupable: false, groups: [], current: null },
  /**
   * Fork (T-1042): whether 'Put tab to sleep' may be offered. `null` hides the
   * item, as when Sleeping tabs is off.
   */
  sleep: boolean | null = null,
  /** Fork (T-1181): an AI app is working in this tab, so its Stop is offered. */
  agent = false,
): MenuEntry[] {
  if (ctx.media_only) {
    const entries: MenuEntry[] = [];
    if (ctx.capture !== null) {
      entries.push({
        kind: "item",
        id: "stopCapture",
        label: stopCaptureLabel(ctx),
        icon: VideoOffIcon,
      });
    }
    entries.push({
      kind: "item",
      id: ctx.muted ? "unmute" : "mute",
      label: ctx.muted ? m.native_capture_unmute_tab() : m.native_capture_mute_tab(),
      icon: ctx.muted ? VolumeHighIcon : VolumeMute01Icon,
      disabled: !ctx.muted && !ctx.page,
    });
    return entries;
  }

  const entries: MenuEntry[] = [
    ctx.essential
      ? {
          kind: "item",
          id: "unkeep",
          label: m.native_remove_from_essentials(),
          icon: PinOffIcon,
        }
      : {
          kind: "item",
          id: "keep",
          label: m.native_add_to_essentials(),
          icon: PinIcon,
          disabled: !ctx.page,
        },
  ];

  if (ctx.essential) {
    // Fork (T-1305): a private window keeps no Essentials, so it has no Edit.
    if (!isPrivate) {
      entries.push({
        kind: "item",
        id: ESSENTIAL_EDIT,
        label: m.essential_edit(),
        icon: PencilEdit02Icon,
      });
    }
    entries.push({
      kind: "item",
      id: ctx.keep_alive ? "unkeepAlive" : "keepAlive",
      label: m.native_keep_running_in_background(),
      icon: Clock01Icon,
      checked: ctx.keep_alive,
      disabled: !(ctx.keep_alive || ctx.can_keep_alive),
    });
  }

  entries.push({
    kind: "item",
    id: "split",
    label: m.native_open_in_split_view(),
    icon: LayoutTwoColumnIcon,
    disabled: !ctx.can_split,
  });

  entries.push(...groupEntries(tabGroups));

  if (!isPrivate) {
    const otherSpaces = spaces.filter((space) => space.id !== activeSpaceId);
    if (otherSpaces.length > 0) {
      entries.push({
        kind: "submenu",
        label: m.native_move_to_space(),
        icon: MoveToIcon,
        entries: otherSpaces.map((space) => ({
          kind: "item",
          id: `space=${space.id}`,
          label: space.name,
          icon: Folder01Icon,
        })),
      });
    }
  }

  entries.push({
    kind: "item",
    id: ctx.muted ? "unmute" : "mute",
    label: ctx.muted ? m.native_unmute_tab() : m.native_mute_tab(),
    icon: ctx.muted ? VolumeHighIcon : VolumeMute01Icon,
    disabled: !ctx.muted && !ctx.page,
  });

  if (ctx.capture !== null) {
    entries.push({
      kind: "item",
      id: "stopCapture",
      label: stopCaptureLabel(ctx),
      icon: VideoOffIcon,
    });
  }

  // Fork (T-1042): sends a background tab to sleep now; the shell checks again.
  if (sleep !== null) {
    entries.push({
      kind: "item",
      id: "sleep",
      label: m.tab_sleep_now(),
      icon: Moon02Icon,
      disabled: !sleep,
    });
  }

  if (agent) {
    entries.push({
      kind: "item",
      id: AGENT_STOP,
      label: m.mcp_agent_tab_stop(),
      icon: StopIcon,
    });
  }

  entries.push(
    { kind: "separator" },
    {
      kind: "item",
      id: "closeOthers",
      label: m.native_close_other_tabs(),
      icon: CancelCircleIcon,
      disabled: !ctx.others,
    },
    {
      kind: "item",
      id: "closeBelow",
      label: m.native_close_tabs_below(),
      icon: ArrowDown01Icon,
      disabled: !ctx.below,
    },
    // What deletes stands last, on its own (T-1228).
    { kind: "separator" },
    {
      kind: "item",
      id: "clearSiteData",
      label: m.native_clear_data_for_this_site_more(),
      icon: Delete02Icon,
      disabled: !ctx.page,
    },
  );

  return entries;
}
