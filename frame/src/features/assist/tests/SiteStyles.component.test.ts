import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import type { AssistSession } from "../lib/assist-session.svelte";
import SiteStyles from "../components/SiteStyles.svelte";

const SITE = "youtube.com";

function stub(styles: { id: string; summary: string; enabled: boolean }[]) {
  return {
    styles: { version: 1, tab: "t1", site: SITE, styles },
    status: null,
    readStyles: async () => {},
    toggleStyle: vi.fn(),
    removeStyle: vi.fn(),
  };
}

test("with no redesign it explains the page and gives example requests", async () => {
  const session = stub([]);
  const screen = await render(SiteStyles, {
    session: session as unknown as AssistSession,
    onback: vi.fn(),
  });
  await expect
    .element(screen.getByRole("button", { name: m.assist_styles_of({ site: SITE }) }))
    .toBeVisible();
  await expect.element(screen.getByText(m.assist_styles_site_help({ site: SITE }))).toBeVisible();
  await expect.element(screen.getByText(m.assist_styles_site_empty({ site: SITE }))).toBeVisible();
  await expect.element(screen.getByText(m.assist_styles_example())).toBeVisible();
});

test("with a redesign it still explains the page, lists it and removes it", async () => {
  const session = stub([{ id: "s1", summary: "No Shorts", enabled: true }]);
  const screen = await render(SiteStyles, {
    session: session as unknown as AssistSession,
    onback: vi.fn(),
  });
  await expect.element(screen.getByText(m.assist_styles_site_help({ site: SITE }))).toBeVisible();
  await expect.element(screen.getByRole("switch", { name: "No Shorts" })).toBeVisible();
  await expect.element(screen.getByText(m.assist_styles_example())).not.toBeInTheDocument();
  await screen.getByRole("button", { name: m.assist_style_remove() }).click();
  expect(session.removeStyle).toHaveBeenCalledWith("s1");
});
