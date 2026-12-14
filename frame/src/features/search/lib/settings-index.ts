import * as m from "$shared/i18n/messages";
import { preferences } from "$domain/preferences";

export type LauncherSettingHit = {
  id: string;
  section: string;
  label: () => string;
};

const ENTRIES: readonly {
  id: string;
  section: string;
  label: () => string;
  keywords?: string;
  enabled?: () => boolean;
}[] = [
  { id: "features", section: "features", label: m.section_features },
  { id: "notifications", section: "notifications", label: m.section_notifications },
  { id: "permissions", section: "permissions", label: m.section_permissions },
  {
    id: "accounts",
    section: "accounts",
    label: m.section_accounts,
    enabled: () => preferences.enabled("mail") || preferences.enabled("calendar"),
  },
  { id: "general", section: "general", label: m.section_general },
  { id: "appearance", section: "appearance", label: m.section_appearance, keywords: "theme font" },
  {
    id: "colours",
    section: "colours",
    label: m.section_colours,
    keywords: "color colour palette swatch",
  },
  { id: "tabs", section: "tabs", label: m.section_tabs },
  { id: "newtab", section: "newtab", label: m.section_newtab },
  { id: "search", section: "search", label: m.section_search },
  {
    id: "privacy",
    section: "privacy",
    label: m.section_privacy,
    keywords: "vpn password blocker adblock",
  },
  { id: "performance", section: "performance", label: m.section_performance, keywords: "sleep" },
  { id: "profiles", section: "profiles", label: m.section_profiles },
  { id: "ai", section: "ai", label: m.section_ai, enabled: () => preferences.aiEnabled() },
  {
    id: "skills",
    section: "skills",
    label: m.section_skills,
    enabled: () => preferences.aiEnabled(),
  },
  {
    id: "memory",
    section: "memory",
    label: m.section_memory,
    enabled: () => preferences.aiEnabled(),
  },
  {
    id: "sites",
    section: "sites",
    label: m.section_sites,
    enabled: () => preferences.aiEnabled(),
  },
  {
    id: "work",
    section: "work",
    label: m.section_work,
    enabled: () => preferences.enabled("work"),
  },
  { id: "mcp", section: "mcp", label: m.section_mcp, enabled: () => preferences.enabled("work") },
  {
    id: "mail",
    section: "mail",
    label: m.section_mail,
    enabled: () => preferences.enabled("mail"),
  },
  {
    id: "mail-general",
    section: "mail-general",
    label: m.section_mail_general,
    keywords: "mail notifications images pictures undo send",
    enabled: () => preferences.enabled("mail"),
  },
  {
    id: "mail-rules",
    section: "mail-rules",
    label: m.section_mail_rules,
    keywords: "mail rules filters sort",
    enabled: () => preferences.enabled("mail"),
  },
  {
    id: "mail-contacts",
    section: "mail-contacts",
    label: m.section_mail_contacts,
    keywords: "mail contacts address book",
    enabled: () => preferences.enabled("mail"),
  },
  {
    id: "mail-encryption",
    section: "mail-encryption",
    label: m.section_mail_encryption,
    keywords: "mail encryption openpgp pgp smime certificate keys",
    enabled: () => preferences.enabled("mail"),
  },
  {
    id: "calendar",
    section: "calendar",
    label: m.section_calendar,
    enabled: () => preferences.enabled("calendar"),
  },
  {
    id: "calendar-time",
    section: "calendar-time",
    label: m.section_calendar_time,
    keywords: "calendar time zone working hours days",
    enabled: () => preferences.enabled("calendar"),
  },
  {
    id: "calendar-reminders",
    section: "calendar-reminders",
    label: m.section_calendar_reminders,
    keywords: "calendar reminders invitations decline cancel",
    enabled: () => preferences.enabled("calendar"),
  },
  {
    id: "calendar-meetings",
    section: "calendar-meetings",
    label: m.section_calendar_meetings,
    keywords: "calendar teams meeting room link",
    enabled: () => preferences.enabled("calendar"),
  },
  {
    id: "focus",
    section: "focus",
    label: m.section_focus,
    enabled: () => preferences.enabled("time"),
  },
  { id: "shortcuts", section: "shortcuts", label: m.section_shortcuts, keywords: "keyboard" },
  { id: "about", section: "about", label: m.section_about, keywords: "logs diagnostics update" },
];

/** Lightweight, side-window-safe settings search for the Launcher (T-256). */
export function searchLauncherSettings(query: string): LauncherSettingHit[] {
  const words = query.trim().toLocaleLowerCase().split(/\s+/u).filter(Boolean);
  if (words.length === 0) return [];
  return ENTRIES.filter((entry) => {
    if (entry.enabled && !entry.enabled()) return false;
    const hay = `${entry.label()} ${entry.section} ${entry.keywords ?? ""}`.toLocaleLowerCase();
    return words.every((word) => hay.includes(word));
  }).map(({ id, section, label }) => ({ id, section, label }));
}
