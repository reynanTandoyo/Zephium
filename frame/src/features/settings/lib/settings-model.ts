import * as m from "$shared/i18n/messages";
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
} from "@hugeicons/core-free-icons";
/** Navigation order: groups in `groups` order, sections within a group as
 *  listed here. Ids are deep-link targets, so a rename changes titles only. */
const allSections = [
  {
    id: "general",
    group: "app",
    title: m.section_general,
    description: m.section_general_description,
    icon: Settings01Icon,
  },
  {
    id: "appearance",
    group: "app",
    title: m.section_appearance,
    description: m.section_appearance_description,
    icon: PaintBoardIcon,
  },
  {
    id: "colours",
    group: "app",
    title: m.section_colours,
    description: m.section_colours_description,
    icon: ColorsIcon,
    words: m.search_words_page_colours,
  },
  {
    id: "tabs",
    group: "browser",
    title: m.section_tabs,
    description: m.section_tabs_description,
    icon: Layers01Icon,
  },
  {
    id: "newtab",
    group: "browser",
    title: m.section_newtab,
    description: m.section_newtab_description,
    icon: Add01Icon,
  },
  {
    id: "search",
    group: "browser",
    title: m.section_search,
    description: m.section_search_description,
    icon: Search01Icon,
  },
  {
    id: "privacy",
    group: "app",
    title: m.section_privacy,
    description: m.section_privacy_description,
    icon: Shield01Icon,
    words: m.search_words_page_privacy,
  },
  {
    id: "focus",
    group: "tools",
    title: m.section_focus,
    description: m.section_focus_description,
    icon: Clock01Icon,
  },
  {
    id: "performance",
    group: "app",
    title: m.section_performance,
    description: m.section_performance_description,
    icon: DashboardSpeed01Icon,
  },
  {
    id: "profiles",
    group: "profiles",
    title: m.section_profiles,
    description: m.section_profiles_description,
    icon: UserMultiple02Icon,
    words: m.search_words_page_profiles,
  },
  {
    id: "work",
    group: "work",
    title: m.section_work,
    description: m.ai_switch_section_description,
    icon: Briefcase02Icon,
    words: m.search_words_page_work,
  },
  {
    id: "ai",
    group: "ai",
    title: m.section_ai,
    description: m.section_ai_description,
    icon: ChipIcon,
  },
  {
    id: "skills",
    group: "ai",
    title: m.section_skills,
    description: m.section_skills_description,
    icon: Mortarboard02Icon,
    words: m.search_words_page_skills,
  },
  {
    id: "memory",
    group: "ai",
    title: m.section_memory,
    description: m.section_memory_description,
    icon: Brain01Icon,
    words: m.search_words_page_memory,
  },
  {
    id: "sites",
    group: "ai",
    title: m.section_sites,
    description: m.section_sites_description,
    icon: Globe02Icon,
    words: m.search_words_page_sites,
  },
  {
    id: "mcp-server",
    group: "ai",
    title: m.section_mcp_server,
    description: m.section_mcp_server_description,
    icon: Plug01Icon,
    words: m.search_words_page_mcp_server,
  },
  {
    id: "mail",
    group: "mail",
    title: m.section_mail_mailboxes,
    description: m.section_mail_mailboxes_description,
    icon: Mail01Icon,
    words: m.search_words_page_mail,
  },
  {
    id: "mail-general",
    group: "mail",
    title: m.section_mail_general,
    description: m.section_mail_general_description,
    icon: SlidersHorizontalIcon,
  },
  {
    id: "mail-rules",
    group: "mail",
    title: m.section_mail_rules,
    description: m.section_mail_rules_description,
    icon: FilterIcon,
    words: m.search_words_page_mail_rules,
  },
  {
    id: "mail-contacts",
    group: "mail",
    title: m.section_mail_contacts,
    description: m.section_mail_contacts_description,
    icon: ContactBookIcon,
    words: m.search_words_page_mail_contacts,
  },
  {
    id: "mail-encryption",
    group: "mail",
    title: m.section_mail_encryption,
    description: m.section_mail_encryption_description,
    icon: SquareLock02Icon,
    words: m.search_words_page_mail_encryption,
  },
  {
    id: "calendar",
    group: "calendar",
    title: m.section_calendar_calendars,
    description: m.section_calendar_calendars_description,
    icon: Calendar01Icon,
    words: m.search_words_page_calendar,
  },
  {
    id: "calendar-time",
    group: "calendar",
    title: m.section_calendar_time,
    description: m.section_calendar_time_description,
    icon: Clock01Icon,
  },
  {
    id: "calendar-reminders",
    group: "calendar",
    title: m.section_calendar_reminders,
    description: m.section_calendar_reminders_description,
    icon: Notification03Icon,
  },
  {
    id: "calendar-meetings",
    group: "calendar",
    title: m.section_calendar_meetings,
    description: m.section_calendar_meetings_description,
    icon: Video01Icon,
  },
  {
    id: "mcp",
    group: "work",
    title: m.section_mcp,
    description: m.section_mcp_description,
    icon: Plug01Icon,
    words: m.search_words_page_mcp,
  },
  {
    id: "features",
    group: "features",
    title: m.section_features,
    description: m.section_features_description,
    icon: DashboardSquare02Icon,
  },
  {
    id: "notifications",
    group: "features",
    title: m.section_notifications,
    description: m.section_notifications_description,
    icon: Notification01Icon,
  },
  {
    id: "permissions",
    group: "features",
    title: m.section_permissions,
    description: m.section_permissions_description,
    icon: Shield01Icon,
  },
  {
    id: "accounts",
    group: "features",
    title: m.section_accounts,
    description: m.section_accounts_description,
    icon: UserAccountIcon,
    words: m.search_words_page_accounts,
  },
  {
    id: "shortcuts",
    group: "app",
    title: m.section_shortcuts,
    description: m.section_shortcuts_description,
    icon: KeyboardIcon,
    words: m.search_words_page_shortcuts,
  },
  {
    id: "about",
    group: "app",
    title: m.section_about,
    description: m.section_about_description,
    icon: InformationCircleIcon,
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
 *  Features, Browser and App pages are always there. */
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
/** Groups in navigation order. Profiles leads the list (T-823), then Features,
 *  both without a heading, followed by App-level settings and then
 *  Browser-specific settings (T-251). */
export const groups = [
  { id: "profiles", label: null },
  { id: "features", label: null },
  { id: "app", label: m.settings_application },
  { id: "browser", label: m.settings_browser },
  { id: "ai", label: m.feature_ai_title },
  { id: "work", label: m.section_work },
  { id: "mail", label: m.mode_mail },
  { id: "calendar", label: m.mode_calendar },
  { id: "tools", label: m.features_tools_group },
] as const;
/** The groups that still have a page, with their pages. */
export const shownGroups = () => {
  const offered = shownSections();
  return groups
    .map((group) => ({ ...group, items: offered.filter((item) => item.group === group.id) }))
    .filter((group) => group.items.length > 0);
};
/** Everyday words a person might type for a page or a setting. */
const everyday = (entry: object) =>
  "words" in entry ? ` ${(entry as { words: () => string }).words()}` : "";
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
