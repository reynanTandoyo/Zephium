import type { SettingsSection } from "./settings-model";
let revision = $state(0);
export const selectionRevision = () => revision;
let current = $state<SettingsSection>("general");
let search = $state("");
let target = $state<string | null>(null);
export const section = () => current;
export const query = () => search;
export const highlighted = () => target;
export function setQuery(value: string) {
  search = value;
  target = null;
}
export function select(value: SettingsSection, field: string | null = null) {
  revision++;
  current = value;
  search = "";
  target = field;
}

/** Another tab of the same page: the focus stays on the tabs, so no new selection. */
export function showPart(value: SettingsSection) {
  current = value;
  target = null;
}

/** Every part another surface may open Settings at, by its id. */
const PAGES = [
  "general",
  "appearance",
  "colours",
  "tabs",
  "newtab",
  "search",
  "privacy",
  "focus",
  "performance",
  "profiles",
  "work",
  "ai",
  "skills",
  "memory",
  "sites",
  "mcp-server",
  "mcp",
  "mail",
  "mail-general",
  "mail-rules",
  "mail-contacts",
  "mail-encryption",
  "calendar",
  "calendar-time",
  "calendar-reminders",
  "calendar-meetings",
  "notifications",
  "permissions",
  "features",
  "accounts",
  "shortcuts",
  "about",
  "websites",
  "passwords",
  "ask",
] as const satisfies readonly SettingsSection[];

export function handleNativeSection(id: string) {
  const section = id.slice("settings.section.".length);
  if (
    id.startsWith("settings.section.") &&
    (section === "connections" || section.startsWith("connections."))
  ) {
    const service = section.slice("connections.".length);
    select("mcp", service ? `connection.${decodeURIComponent(service).toLowerCase()}` : null);
    return;
  }
  if (id.startsWith("settings.section.") && (PAGES as readonly string[]).includes(section))
    select(section as SettingsSection);
}
