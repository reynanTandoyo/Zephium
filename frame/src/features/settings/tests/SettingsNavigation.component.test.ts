import { expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { flushSync } from "svelte";
import { afterEach } from "vitest";
import { preferences } from "$domain/preferences";
import { emitNativeEvent } from "$shared/testing/native-events";
import * as settings from "../lib/settings-state.svelte";
import "$styles/global.css";
import SettingsNavigation from "../components/SettingsNavigation.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

test("the current page's plate travels to the page chosen next", async () => {
  await page.viewport(400, 900);
  const screen = await render(SettingsNavigation);
  const items = [...screen.container.querySelectorAll<HTMLElement>(".settings-nav-item")];
  const current = items.find((item) => item.getAttribute("aria-current") === "page")!;
  const next = items.at(-1)!;
  expect(next).not.toBe(current);

  next.click();
  flushSync();
  const glides = screen.container.querySelectorAll<HTMLElement>(".selection-glide");
  expect(glides).toHaveLength(1);
  expect(next.getAttribute("aria-current")).toBe("page");
  expect(next.hasAttribute("data-gliding")).toBe(true);
  await expect.poll(() => glides[0]!.isConnected, { timeout: 2000 }).toBe(false);
  expect(next.hasAttribute("data-gliding")).toBe(false);
});

test("the navigation lists the groups and has no account or identity card", async () => {
  await page.viewport(400, 900);
  settings.select("general");
  const screen = await render(SettingsNavigation);
  const groups = [...screen.container.querySelectorAll(".settings-nav-group h2")].map(
    (heading) => heading.textContent,
  );
  expect(groups).toEqual(["App", "Browser", "AI", "Work", "Mail", "Calendar", "Tools"]);
  // Profiles leads the list and Features follows it; neither has a heading of its own.
  const [profiles, features] = [...screen.container.querySelectorAll(".settings-nav-group")];
  expect(profiles?.querySelector(".settings-nav-item")?.textContent).toBe("Profiles");
  expect(profiles?.querySelector("h2")).toBeNull();
  expect(features?.querySelector(".settings-nav-item")?.textContent).toBe("Features");
  expect(features?.querySelector("h2")).toBeNull();
  expect(screen.container.textContent).not.toContain("Plugins");
  expect(screen.container.querySelector(".identity-slot")).toBeNull();
  expect(screen.getByRole("button", { name: /^Sign in/u }).elements()).toHaveLength(0);
  expect(screen.container.querySelectorAll('[aria-current="page"]')).toHaveLength(1);
  await screen.unmount();
});

test("Profiles, at the top of the list, opens its page", async () => {
  await page.viewport(400, 900);
  settings.select("general");
  const screen = await render(SettingsNavigation);
  const profiles = screen.getByRole("button", { name: "Profiles" }).element() as HTMLElement;
  profiles.click();
  flushSync();
  expect(settings.section()).toBe("profiles");
  expect(profiles.getAttribute("aria-current")).toBe("page");
  await screen.unmount();
});

afterEach(() => preferences.dispose());

const entries = (root: HTMLElement) =>
  [...root.querySelectorAll(".settings-nav-group")].map((group) => ({
    heading: group.querySelector("h2")?.textContent ?? null,
    items: [...group.querySelectorAll(".settings-nav-item")].map((item) => item.textContent),
  }));
// The pages that are always there, under Features; Accounts joins them while Mail or Calendar is on.
const FEATURES = ["Features", "Notifications", "Permissions"];
const MAIL = ["Mailboxes", "Reading and sending", "Rules", "Contacts", "Encryption"];
const CALENDAR = ["Calendars", "Time zones and hours", "Reminders and invitations", "Meetings"];
const flip = (feature: string, on: boolean) => {
  emitNativeEvent("uiCommand", `preference.${feature}.enabled=${on}`);
  flushSync();
};

test("each feature's pages come and go with its switch, the frame staying put", async () => {
  await page.viewport(400, 900);
  await preferences.init();
  settings.select("general");
  const screen = await render(SettingsNavigation);
  const root = screen.container;
  // The test host does not fix the sidebar's height, so only the list's own
  // height may follow its content; everything else keeps its rectangle.
  const frame = () =>
    ["nav", ".settings-panel-header", ".settings-sidebar-search", ".settings-navigation-list"].map(
      (selector) => {
        const { x, y, width } = root.querySelector(selector)!.getBoundingClientRect();
        return { x, y, width };
      },
    );
  const before = frame();
  const labels = (heading: string) =>
    entries(root).find((group) => group.heading === heading)?.items;
  // The unlabelled group that holds Features (Profiles is an unlabelled group too).
  const featureLabels = () =>
    entries(root).find((group) => group.items.includes("Features"))?.items;

  // Accounts is the one list for Mail and Calendar: it sits under Features while either is on.
  expect(featureLabels()).toEqual([...FEATURES, "Accounts"]);
  expect(labels("AI")).toEqual(["Models", "Skills", "Memory", "Site access", "AI access"]);
  expect(labels("Work")).toEqual(["Work", "Connections"]);
  expect(labels("Tools")).toEqual(["Time & focus"]);

  flip("ai", false);
  await expect.poll(() => labels("AI")).toBeUndefined();
  expect(labels("Work")).toEqual(["Work", "Connections"]);
  expect(frame()).toEqual(before);
  flip("ai", true);
  await expect
    .poll(() => labels("AI"))
    .toEqual(["Models", "Skills", "Memory", "Site access", "AI access"]);

  flip("work", false);
  await expect.poll(() => labels("Work")).toBeUndefined();
  expect(labels("AI")).toHaveLength(5);
  flip("time", false);
  await expect.poll(() => labels("Tools")).toBeUndefined();
  expect(entries(root).map((group) => group.heading)).toEqual([
    null,
    null,
    "App",
    "Browser",
    "AI",
    "Mail",
    "Calendar",
  ]);
  expect(frame()).toEqual(before);

  flip("ai", false);
  await expect
    .poll(() => entries(root).map((group) => group.heading))
    .toEqual([null, null, "App", "Browser", "Mail", "Calendar"]);
  expect(labels("Mail")).toEqual(MAIL);
  expect(labels("Calendar")).toEqual(CALENDAR);
  expect(frame()).toEqual(before);

  flip("mail", false);
  await expect.poll(() => labels("Mail")).toBeUndefined();
  expect(labels("Calendar")).toEqual(CALENDAR);
  // Calendar alone keeps the accounts list.
  expect(featureLabels()).toEqual([...FEATURES, "Accounts"]);
  flip("calendar", false);
  await expect
    .poll(() => entries(root).map((group) => group.heading))
    .toEqual([null, null, "App", "Browser"]);
  expect(featureLabels()).toEqual(FEATURES);
  expect(frame()).toEqual(before);
  flip("mail", true);
  await expect.poll(() => labels("Mail")).toEqual(MAIL);
  expect(featureLabels()).toEqual([...FEATURES, "Accounts"]);
  expect(frame()).toEqual(before);
  await screen.unmount();
});

test("a page that left with its feature shows Features, current in the list", async () => {
  await page.viewport(400, 900);
  await preferences.init();
  settings.select("skills");
  const screen = await render(SettingsNavigation);
  const current = () =>
    [...screen.container.querySelectorAll('[aria-current="page"]')].map((item) => item.textContent);
  expect(current()).toEqual(["Skills"]);
  flip("ai", false);
  await expect.poll(current).toEqual(["Features"]);
  flip("ai", true);
  await expect.poll(current).toEqual(["Skills"]);
  await screen.unmount();
});
