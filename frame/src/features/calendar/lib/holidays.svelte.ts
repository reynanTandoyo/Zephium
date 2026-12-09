import { SvelteMap } from "svelte/reactivity";
import { commands } from "$shared/ipc/bindings";

const TZ_COUNTRY: Record<string, string> = {
  "Europe/Berlin": "DE",
  "Europe/Busingen": "DE",
  "Europe/Vienna": "AT",
  "Europe/Zurich": "CH",
  "Europe/London": "GB",
  "Europe/Paris": "FR",
  "Europe/Amsterdam": "NL",
  "Europe/Brussels": "BE",
  "Europe/Luxembourg": "LU",
  "Europe/Madrid": "ES",
  "Europe/Rome": "IT",
  "Europe/Warsaw": "PL",
  "Europe/Prague": "CZ",
  "Europe/Stockholm": "SE",
  "Europe/Oslo": "NO",
  "Europe/Copenhagen": "DK",
  "Europe/Helsinki": "FI",
  "Europe/Dublin": "IE",
  "Europe/Lisbon": "PT",
  "Europe/Athens": "GR",
  "Asia/Tokyo": "JP",
  "Asia/Seoul": "KR",
  "Asia/Singapore": "SG",
  "Asia/Jakarta": "ID",
  "Australia/Sydney": "AU",
  "Australia/Melbourne": "AU",
  "America/Toronto": "CA",
  "America/Vancouver": "CA",
  "America/New_York": "US",
  "America/Chicago": "US",
  "America/Denver": "US",
  "America/Los_Angeles": "US",
};

function detectCountryCode(): string {
  try {
    const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
    if (tz && TZ_COUNTRY[tz]) return TZ_COUNTRY[tz];
  } catch {
    // Ignore unsupported Intl environments.
  }
  const lang = typeof navigator !== "undefined" ? navigator.language : "";
  const match = /-([A-Za-z]{2})\b/u.exec(lang);
  if (match) return match[1]!.toUpperCase();
  return "DE";
}

function isoDate(day: Date): string {
  const y = day.getFullYear();
  const m = String(day.getMonth() + 1).padStart(2, "0");
  const d = String(day.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

const holidayMap = new SvelteMap<string, string>();
const loadedYears: Record<string, true> = {};

function ensureYear(year: number) {
  const country = detectCountryCode();
  const key = `${country}:${year}`;
  if (loadedYears[key]) return;
  loadedYears[key] = true;
  queueMicrotask(() => {
    try {
      if (typeof commands.calendarPublicHolidays !== "function") return;
      Promise.resolve(commands.calendarPublicHolidays(country, year))
        .then((reply) => {
          if (reply.status !== "ok") return;
          for (const item of reply.data) {
            holidayMap.set(item.date, item.name);
          }
        })
        .catch(() => {});
    } catch {
      // Optional command: ignore when unmocked in isolated component tests.
    }
  });
}

export function holidayName(day: Date): string | null {
  ensureYear(day.getFullYear());
  return holidayMap.get(isoDate(day)) ?? null;
}

export function isRedDay(day: Date): boolean {
  return day.getDay() === 0 || holidayName(day) !== null;
}
