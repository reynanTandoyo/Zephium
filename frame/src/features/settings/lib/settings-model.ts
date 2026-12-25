import * as m from "$shared/i18n/messages";
import { searchWords } from "./search-words";
import { preferences } from "$domain/preferences";
import { fields } from "./catalog";
import { IS_MAC, IS_WINDOWS } from "$shared/platform";
import {
  Settings01Icon,
  PaintBoardIcon,
  Add01Icon,
  Layers01Icon,
  Search01Icon,
  Shield01Icon,
  KeyboardIcon,
  Globe02Icon,
  ChipIcon,
  Briefcase02Icon,
  Clock01Icon,
  DashboardSpeed01Icon,
  InformationCircleIcon,
  UserMultiple02Icon,
  Mortarboard02Icon,
  Brain01Icon,
  Plug01Icon,
  Mail01Icon,
  Calendar01Icon,
  DashboardSquare02Icon,
  Notification01Icon,
  UserAccountIcon,
  SlidersHorizontalIcon,
  FilterIcon,
  ContactBookIcon,
  SquareLock02Icon,
  Notification03Icon,
  Video01Icon,
  ColorsIcon,
  SparklesIcon,
} from "@hugeicons/core-free-icons";
import type { IconSvgElement } from "@hugeicons/svelte";
/** The parts of Settings. Each is one view with one id; `pages` below says on
 *  which page it stands. Ids are deep-link targets, so a rename changes titles
 *  only, and a part that moves to another page keeps every link to it. */
const allSections = [
  {
    id: "general",
    title: m.section_general,
    description: m.section_general_description,
    icon: Settings01Icon,
  },
  {
    id: "appearance",
    title: m.section_appearance,
    description: m.section_appearance_description,
    icon: PaintBoardIcon,
  },
  {
    id: "colours",
    title: m.section_colours,
    description: m.section_colours_description,
    icon: ColorsIcon,
    words: searchWords.pageColours,
  },
  {
    id: "tabs",
    title: m.section_tabs,
    description: m.section_tabs_description,
    icon: Layers01Icon,
  },
  {
    id: "newtab",
    title: m.section_newtab,
    description: m.section_newtab_description,
    icon: Add01Icon,
  },
  {
    id: "search",
    title: m.section_search,
    description: m.section_search_description,
    icon: Search01Icon,
  },
  {
    id: "privacy",
    title: m.section_privacy,
    description: m.section_privacy_description,
    icon: Shield01Icon,
    words: searchWords.pagePrivacy,
  },
  {
    id: "focus",
    title: m.section_focus,
    description: m.section_focus_description,
    icon: Clock01Icon,
  },
  {
    id: "performance",
    title: m.section_performance,
    description: m.section_performance_description,
    icon: DashboardSpeed01Icon,
  },
  {
    id: "profiles",
    title: m.section_profiles,
    description: m.section_profiles_description,
    icon: UserMultiple02Icon,
    words: searchWords.pageProfiles,
  },
  {
    id: "work",
    title: m.section_work,
    description: m.ai_switch_section_description,
    icon: Briefcase02Icon,
    words: searchWords.pageWork,
  },
  {
    id: "ai",
    title: m.section_ai,
    description: m.section_ai_description,
    icon: ChipIcon,
  },
  {
    id: "skills",
    title: m.section_skills,
    description: m.section_skills_description,
    icon: Mortarboard02Icon,
    words: searchWords.pageSkills,
  },
  {
    id: "memory",
    title: m.section_memory,
    description: m.section_memory_description,
    icon: Brain01Icon,
    words: searchWords.pageMemory,
  },
  {
    id: "sites",
    title: m.section_sites,
    description: m.section_sites_description,
    icon: Globe02Icon,
    words: searchWords.pageSites,
  },
  {
    id: "mcp-server",
    title: m.section_mcp_server,
    description: m.section_mcp_server_description,
    icon: Plug01Icon,
    words: searchWords.pageMcpServer,
  },
  {
    id: "mail",
    title: m.section_mail_mailboxes,
    description: m.section_mail_mailboxes_description,
    icon: Mail01Icon,
    words: searchWords.pageMail,
  },
  {
    id: "mail-general",
    title: m.section_mail_general,
    description: m.section_mail_general_description,
    icon: SlidersHorizontalIcon,
  },
  {
    id: "mail-rules",
    title: m.section_mail_rules,
    description: m.section_mail_rules_description,
    icon: FilterIcon,
    words: searchWords.pageMailRules,
  },
  {
    id: "mail-contacts",
    title: m.section_mail_contacts,
    description: m.section_mail_contacts_description,
    icon: ContactBookIcon,
    words: searchWords.pageMailContacts,
  },
  {
    id: "mail-encryption",
    title: m.section_mail_encryption,
    description: m.section_mail_encryption_description,
    icon: SquareLock02Icon,
    words: searchWords.pageMailEncryption,
  },
  {
    id: "calendar",
    title: m.section_calendar_calendars,
    description: m.section_calendar_calendars_description,
    icon: Calendar01Icon,
    words: searchWords.pageCalendar,
  },
  {
    id: "calendar-time",
    title: m.section_calendar_time,
    description: m.section_calendar_time_description,
    icon: Clock01Icon,
  },
  {
    id: "calendar-reminders",
    title: m.section_calendar_reminders,
    description: m.section_calendar_reminders_description,
    icon: Notification03Icon,
  },
  {
    id: "calendar-meetings",
    title: m.section_calendar_meetings,
    description: m.section_calendar_meetings_description,
    icon: Video01Icon,
  },
  {
    id: "mcp",
    title: m.section_mcp,
    description: m.section_mcp_description,
    icon: Plug01Icon,
    words: searchWords.pageMcp,
  },
  {
    id: "features",
    title: m.section_features,
    description: m.section_features_description,
    icon: DashboardSquare02Icon,
  },
  {
    id: "notifications",
    title: m.section_notifications,
    description: m.section_notifications_description,
    icon: Notification01Icon,
  },
  {
    id: "permissions",
    title: m.section_permissions,
    description: m.section_permissions_description,
    icon: Shield01Icon,
  },
  {
    id: "accounts",
    title: m.section_accounts,
    description: m.section_accounts_description,
    icon: UserAccountIcon,
    words: searchWords.pageAccounts,
  },
  {
    id: "shortcuts",
    title: m.section_shortcuts,
    description: m.section_shortcuts_description,
    icon: KeyboardIcon,
    words: searchWords.pageShortcuts,
  },
  {
    id: "about",
    title: m.section_about,
    description: m.section_about_description,
    icon: InformationCircleIcon,
  },
  {
    id: "websites",
    title: m.site_settings_title,
    description: m.site_settings_help,
    icon: Globe02Icon,
    words: searchWords.pageWebsites,
  },
  {
    id: "passwords",
    title: m.section_passwords,
    description: m.section_passwords_description,
    icon: SquareLock02Icon,
    words: searchWords.pagePasswords,
  },
  {
    id: "ask",
    title: m.ask2_settings_group,
    description: m.ask2_settings_group_note,
    icon: SparklesIcon,
    words: searchWords.pageAsk,
  },
] as const;
export type SettingsSection = (typeof allSections)[number]["id"];
/** Placeholder settings, made to review a design before it works, appear
 *  only in development builds. A release offers only what works. */
export const showPreviews = import.meta.env.DEV;
/** Sections that hold nothing but placeholders today. */
const previewSections = new Set<SettingsSection>();
export const sections = allSections.filter(
  (section) => showPreviews || !previewSections.has(section.id),
);
/** Pages that leave with their feature's switch (DEC-023). Models, Skills,
 *  Memory and Site access are AI settings; Work and Connections are Work's.
 *  the others are always there. */
const featureSections: Partial<Record<SettingsSection, () => boolean>> = {
  work: () => preferences.enabled("work"),
  mcp: () => preferences.enabled("work"),
  mail: () => preferences.enabled("mail"),
  "mail-general": () => preferences.enabled("mail"),
  "mail-rules": () => preferences.enabled("mail"),
  "mail-contacts": () => preferences.enabled("mail"),
  "mail-encryption": () => preferences.enabled("mail"),
  calendar: () => preferences.enabled("calendar"),
  "calendar-time": () => preferences.enabled("calendar"),
  "calendar-reminders": () => preferences.enabled("calendar"),
  "calendar-meetings": () => preferences.enabled("calendar"),
  // One list for both, so it stays while either one is switched on (T-234).
  accounts: () => preferences.enabled("mail") || preferences.enabled("calendar"),
  focus: () => preferences.enabled("time"),
  ai: preferences.aiEnabled,
  ask: preferences.aiEnabled,
  skills: preferences.aiEnabled,
  memory: preferences.aiEnabled,
  sites: preferences.aiEnabled,
  // Fork: the server behind it is Windows only (DEC-121).
  "mcp-server": IS_MAC ? () => false : preferences.aiEnabled,
};
export const shownSections = () =>
  sections.filter((section) => featureSections[section.id]?.() ?? true);
/** The page that shows for a wanted one: the wanted page while it is
 *  offered, else Features, which is always there. */
export const effectiveSection = (wanted: SettingsSection) => {
  const offered = shownSections();
  return (
    offered.find((section) => section.id === wanted) ??
    offered.find((section) => section.id === "features") ??
    offered[0]!
  );
};
/**
 * The pages of the side list, in order (T-1207). A page with several parts
 * shows them as small tabs under its title, the first one first. A part of a
 * switched-off feature leaves its page; a page without parts leaves the list.
 */
const pages = [
  { id: "profiles", group: "top", parts: ["profiles"] },
  { id: "features", group: "top", parts: ["features"] },
  { id: "accounts", group: "top", parts: ["accounts", "mail", "calendar"] },
  { id: "notifications", group: "top", parts: ["notifications"] },
  { id: "general", group: "app", parts: ["general"] },
  { id: "appearance", group: "app", parts: ["appearance", "colours"] },
  { id: "performance", group: "app", parts: ["performance"] },
  { id: "shortcuts", group: "app", parts: ["shortcuts"] },
  { id: "tabs", group: "browser", parts: ["tabs", "newtab"] },
  { id: "search", group: "browser", parts: ["search"] },
  { id: "privacy", group: "browser", parts: ["privacy"] },
  {
    id: "websites",
    group: "browser",
    title: m.section_websites,
    parts: ["websites", "permissions"],
  },
  { id: "passwords", group: "browser", parts: ["passwords"] },
  {
    id: "mail",
    group: "tools",
    title: m.section_mail,
    icon: Mail01Icon,
    parts: ["mail-general", "mail-rules", "mail-contacts", "mail-encryption"],
  },
  {
    id: "calendar",
    group: "tools",
    title: m.section_calendar,
    icon: Calendar01Icon,
    parts: ["calendar-time", "calendar-reminders", "calendar-meetings"],
  },
  {
    id: "ai",
    group: "tools",
    title: m.feature_ai_title,
    icon: ChipIcon,
    parts: ["ai", "ask", "skills", "memory", "sites", "mcp-server"],
  },
  { id: "work", group: "tools", parts: ["work", "mcp"] },
  { id: "focus", group: "tools", parts: ["focus"] },
  { id: "about", group: "end", parts: ["about"] },
] as const satisfies readonly {
  id: string;
  group: string;
  title?: () => string;
  icon?: IconSvgElement;
  parts: readonly SettingsSection[];
}[];
/** The groups of the side list; the first and the last have no heading. */
export const groups = [
  { id: "top", label: null },
  { id: "app", label: m.settings_application },
  { id: "browser", label: m.settings_browser },
  { id: "tools", label: m.features_tools_group },
  { id: "end", label: null },
] as const;
/** The offered pages with their offered parts. */
export const shownPages = () => {
  const offered = shownSections();
  return pages.flatMap((page) => {
    const parts = page.parts.flatMap((id) => offered.find((section) => section.id === id) ?? []);
    const first = parts[0];
    if (!first) return [];
    return [
      {
        id: page.id,
        group: page.group,
        title: "title" in page ? page.title : first.title,
        icon: "icon" in page ? page.icon : first.icon,
        parts,
      },
    ];
  });
};
/** The offered page a part stands on. */
export const pageOf = (part: SettingsSection) => {
  const offered = shownPages();
  return offered.find((page) => page.parts.some((section) => section.id === part)) ?? offered[0]!;
};
/** The groups that still have a page, with their pages. */
export const shownGroups = () => {
  const offered = shownPages();
  return groups
    .map((group) => ({ ...group, items: offered.filter((page) => page.group === group.id) }))
    .filter((group) => group.items.length > 0);
};
/** Everyday words a person might type for a page or a setting. */
const everyday = (entry: object) =>
  "words" in entry ? ` ${(entry as { words: string }).words}` : "";
export function searchSettings(query: string) {
  const words = query.trim().toLocaleLowerCase().split(/\s+/u);
  const matches = (text: string) => words.every((word) => text.toLocaleLowerCase().includes(word));
  const offered = shownSections();
  const shown = new Set<string>(offered.map((section) => section.id));
  const preferences = Object.entries(fields)
    .filter(
      ([, field]) =>
        shown.has(field.section) &&
        (showPreviews || !("preview" in field)) &&
        (!("windowsOnly" in field) || IS_WINDOWS) &&
        matches(field.label() + " " + field.description() + everyday(field)),
    )
    .map(([id, field]) => ({
      id,
      section: field.section,
      label: field.label,
      description: field.description,
      target: id as string | null,
    }));
  const destinations = offered
    .filter(
      (section) =>
        matches(section.title() + everyday(section)) &&
        !preferences.some((field) => field.section === section.id),
    )
    .map((section) => ({
      id: `section:${section.id}`,
      section: section.id,
      label: section.title,
      description: section.description,
      target: null as string | null,
    }));
  return [...destinations, ...preferences];
}
export function searchSections(query: string) {
  const words = query.trim().toLocaleLowerCase().split(/\s+/u);
  return shownSections().filter((section) =>
    words.every((word) =>
      [
        section.title(),
        section.description(),
        everyday(section),
        ...Object.entries(fields)
          .filter(
            ([, f]) =>
              f.section === section.id &&
              (showPreviews || !("preview" in f)) &&
              (!("windowsOnly" in f) || IS_WINDOWS),
          )
          .flatMap(([, f]) => [f.label(), f.description(), everyday(f)]),
      ]
        .join(" ")
        .toLocaleLowerCase()
        .includes(word),
    ),
  );
}
